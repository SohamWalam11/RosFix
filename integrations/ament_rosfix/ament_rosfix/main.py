# Copyright 2026 The rosfix authors. Licensed under MIT OR Apache-2.0.
"""ament_rosfix: run rosfix's ROS 2 static checks like the other ament linters.

rosfix analyses a whole workspace at once (launch files, parameter files, C++ and Python
nodes, package manifests, robot descriptions), so each path given is analysed as one unit.
Findings are printed as ``file:line:column: severity [RULE] message`` and, with
``--xunit-file``, written as an xUnit report for ``colcon test-result``.
"""

import argparse
import json
import os
import shutil
import subprocess
import sys
import time
from xml.sax.saxutils import escape, quoteattr

SEVERITY_RANK = {'info': 0, 'warning': 1, 'error': 2}


def main(argv=sys.argv[1:]):
    parser = argparse.ArgumentParser(
        description='Check ROS 2 packages with rosfix (cross-file static analysis).',
        formatter_class=argparse.ArgumentDefaultsHelpFormatter,
    )
    parser.add_argument(
        'paths', nargs='*', default=[os.curdir],
        help='Workspaces or package directories to check')
    parser.add_argument(
        '--fail-on', choices=sorted(SEVERITY_RANK, key=SEVERITY_RANK.get), default='error',
        help='Lowest severity that fails the check')
    parser.add_argument(
        '--rosfix', default=None,
        help='rosfix executable (default: rosfix on PATH)')
    parser.add_argument(
        '--xunit-file', help='Generate an xUnit compliant XML file')
    args = parser.parse_args(argv)

    exe = args.rosfix or shutil.which('rosfix')
    if exe is None:
        print("ament_rosfix: 'rosfix' was not found on PATH; install it with "
              "'pip install rosfix' or 'rosdep install' (key python3-rosfix-pip)",
              file=sys.stderr)
        return 1

    start = time.time()
    findings = []
    errors = []
    for path in args.paths:
        found, error = run_rosfix(exe, path)
        findings.extend(found)
        if error:
            errors.append(error)
    elapsed = time.time() - start

    threshold = SEVERITY_RANK[args.fail_on]
    failing = [f for f in findings if SEVERITY_RANK.get(f['severity'], 0) >= threshold]
    for f in findings:
        print(format_finding(f))
    for e in errors:
        print(e, file=sys.stderr)
    print()
    print('%d finding(s), %d at or above %s' % (len(findings), len(failing), args.fail_on))

    if args.xunit_file:
        folder = os.path.dirname(args.xunit_file)
        if folder:
            os.makedirs(folder, exist_ok=True)
        with open(args.xunit_file, 'w', encoding='utf-8') as out:
            out.write(xunit_report(findings, failing, errors, args.xunit_file, elapsed))

    return 1 if failing or errors else 0


def run_rosfix(exe, path):
    """Analyse one path; returns (findings, error message or None)."""
    cmd = [exe, path, '--format', 'json', '--fail-on', 'never']
    try:
        proc = subprocess.run(cmd, capture_output=True, text=True, encoding='utf-8')
    except OSError as e:
        return [], 'ament_rosfix: could not run %s: %s' % (exe, e)
    try:
        report = json.loads(proc.stdout)
    except ValueError:
        detail = (proc.stderr or proc.stdout).strip().splitlines()[-1:] or ['no output']
        return [], 'ament_rosfix: rosfix failed on %s (exit %d): %s' % (
            path, proc.returncode, detail[0])
    findings = []
    for d in report.get('diagnostics', []):
        loc = d.get('location') or {}
        file = loc.get('file') or ''
        findings.append({
            'rule': d.get('rule', ''),
            'severity': d.get('severity', 'info'),
            'message': d.get('message', ''),
            'file': os.path.join(path, file) if file and path != os.curdir else file,
            'line': loc.get('line', 0),
            'column': loc.get('column', 0),
        })
    return findings, None


def format_finding(f):
    return '%s:%s:%s: %s [%s] %s' % (
        f['file'], f['line'], f['column'], f['severity'], f['rule'], f['message'])


def xunit_report(findings, failing, errors, xunit_file, elapsed):
    """One testcase per finding (failures for those at or above the threshold), or a single
    passing testcase when there is nothing to report, as the other ament linters do."""
    name = os.path.splitext(os.path.basename(xunit_file))[0]
    if name.endswith('.xunit'):
        name = name[:-len('.xunit')]
    failing_ids = {id(f) for f in failing}
    cases = []
    for f in findings:
        case = '  <testcase name=%s classname="%s" time="0">' % (
            quoteattr('%s (%s:%s:%s)' % (f['rule'], f['file'], f['line'], f['column'])), name)
        if id(f) in failing_ids:
            case += '\n    <failure message=%s>%s</failure>\n  ' % (
                quoteattr('%s %s' % (f['rule'], f['message'])), escape(format_finding(f)))
        else:
            case += '\n    <skipped message=%s/>\n  ' % quoteattr(
                '%s (below the failure threshold)' % f['severity'])
        cases.append(case + '</testcase>')
    for e in errors:
        cases.append('  <testcase name="rosfix run" classname="%s" time="0">\n'
                     '    <error message=%s/>\n  </testcase>' % (name, quoteattr(e)))
    if not cases:
        cases.append('  <testcase name="rosfix" classname="%s" time="0"/>' % name)
    skipped = len(findings) - len(failing)
    return (
        '<?xml version="1.0" encoding="UTF-8"?>\n'
        '<testsuite name="%s" tests="%d" failures="%d" errors="%d" skipped="%d" time="%.3f">\n'
        '%s\n</testsuite>\n' % (
            name, len(cases), len(failing), len(errors), skipped, elapsed, '\n'.join(cases)))


if __name__ == '__main__':
    sys.exit(main())
