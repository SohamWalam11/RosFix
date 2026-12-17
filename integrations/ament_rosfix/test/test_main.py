# Copyright 2026 The rosfix authors. Licensed under MIT OR Apache-2.0.
"""Tests of ament_rosfix with a stand-in rosfix that prints a fixed JSON report."""

import json
import os
import stat
import sys
import xml.etree.ElementTree as ET

from ament_rosfix.main import main

REPORT = {
    'version': 1,
    'diagnostics': [
        {'rule': 'P003', 'severity': 'error', 'message': 'parameter `max_sped` is not declared',
         'location': {'file': 'config/params.yaml', 'line': 4, 'column': 5}},
        {'rule': 'T005', 'severity': 'info', 'message': 'topic `/scan` has no publisher',
         'location': {'file': 'launch/robot.launch.py', 'line': 12, 'column': 9}},
    ],
}


def fake_rosfix(tmp_path, report=REPORT, exit_code=0):
    """A script that behaves like `rosfix PATH --format json --fail-on never`."""
    data = tmp_path / 'report.json'
    data.write_text(json.dumps(report))
    if os.name == 'nt':
        exe = tmp_path / 'rosfix.cmd'
        exe.write_text('@"%s" -c "import sys; sys.stdout.write(open(r\'%s\').read())"\n'
                       '@exit /b %d\n' % (sys.executable, data, exit_code))
    else:
        exe = tmp_path / 'rosfix'
        exe.write_text('#!%s\nimport sys\nsys.stdout.write(open(%r).read())\nsys.exit(%d)\n'
                       % (sys.executable, str(data), exit_code))
        exe.chmod(exe.stat().st_mode | stat.S_IEXEC)
    return str(exe)


def test_errors_fail_and_are_reported(tmp_path, capsys):
    xunit = tmp_path / 'rosfix.xunit.xml'
    rc = main(['--rosfix', fake_rosfix(tmp_path), '--xunit-file', str(xunit), '.'])
    out = capsys.readouterr().out
    assert rc == 1
    assert 'config/params.yaml:4:5: error [P003] parameter `max_sped` is not declared' in out
    suite = ET.parse(str(xunit)).getroot()
    assert suite.get('failures') == '1'
    assert suite.get('skipped') == '1'
    assert len(suite.findall('testcase')) == 2


def test_threshold_controls_the_exit_code(tmp_path):
    exe = fake_rosfix(tmp_path)
    assert main(['--rosfix', exe, '--fail-on', 'error', '.']) == 1
    only_info = {'diagnostics': [REPORT['diagnostics'][1]]}
    exe = fake_rosfix(tmp_path, only_info)
    assert main(['--rosfix', exe, '--fail-on', 'error', '.']) == 0
    assert main(['--rosfix', exe, '--fail-on', 'info', '.']) == 1


def test_clean_package_passes_with_one_testcase(tmp_path):
    xunit = tmp_path / 'out' / 'rosfix.xunit.xml'
    rc = main(['--rosfix', fake_rosfix(tmp_path, {'diagnostics': []}),
               '--xunit-file', str(xunit), '.'])
    assert rc == 0
    suite = ET.parse(str(xunit)).getroot()
    assert suite.get('tests') == '1' and suite.get('failures') == '0'


def test_broken_rosfix_is_an_error(tmp_path, capsys):
    data = tmp_path / 'x'
    data.mkdir()
    exe = fake_rosfix(data, report='not json', exit_code=2)
    (data / 'report.json').write_text('not json')
    assert main(['--rosfix', exe, '.']) == 1
    assert 'rosfix failed' in capsys.readouterr().err


def test_paths_are_prefixed_for_other_directories(tmp_path, capsys):
    main(['--rosfix', fake_rosfix(tmp_path), 'src/my_pkg'])
    out = capsys.readouterr().out
    assert os.path.join('src/my_pkg', 'config/params.yaml') + ':4:5' in out
