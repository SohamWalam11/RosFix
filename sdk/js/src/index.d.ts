// Types for rosfix plugin protocol 1. String unions list the values rosfix sends today;
// `(string & {})` keeps them open, because later releases may add values.

type Open<T extends string> = T | (string & {});

export type FileKind = Open<
  | "manifest" | "cmakelists" | "setup_py" | "setup_cfg" | "launch_py" | "launch_xml"
  | "launch_yaml" | "param_yaml" | "rviz" | "urdf" | "cpp" | "python" | "security"
  | "bt_xml" | "moveit" | "gzbridge" | "ros1" | "interface" | "other"
>;
export type NodeKind = Open<"node" | "lifecycle_node" | "composable" | "container">;
export type Implementation = Open<"resolved" | "external" | "unresolved">;
export type EndpointKind = Open<
  | "publisher" | "subscription" | "service_server" | "service_client"
  | "action_server" | "action_client"
>;
export type Reliability = Open<"reliable" | "best_effort">;
export type Durability = Open<"volatile" | "transient_local">;
export type BuildType = Open<"ament_cmake" | "ament_python" | "cmake" | "unknown">;
export type DependKind = Open<"depend" | "build" | "build_export" | "exec" | "test" | "buildtool">;
export type Severity = "info" | "warning" | "error";

/** A location: workspace-relative path, 1-based line, 1-based column in characters. */
export interface At {
  path: string;
  line: number;
  column: number;
}

export interface File {
  path: string;
  kind: FileKind;
  text: string;
}

export interface Param {
  name: string;
  /** The value as JSON, or null when it is not a literal (then `raw` holds it). */
  value: unknown;
  raw: string | null;
  at: At;
}

export interface Remap {
  from: string;
  to: string;
}

export interface Qos {
  reliability: Reliability | null;
  durability: Durability | null;
  depth: number | null;
  keep_all: boolean;
}

export interface Endpoint {
  kind: EndpointKind;
  /** Fully resolved, after namespaces and remaps. */
  name: string;
  type: string | null;
  qos: Qos;
  at: At;
}

export interface Node {
  kind: NodeKind;
  package: string;
  executable: string;
  name: string | null;
  namespace: string;
  fq_name: string | null;
  declared_at: At;
  implementation: Implementation;
  /** In load order; the last entry for a name wins. */
  parameters: Param[];
  remaps: Remap[];
  endpoints: Endpoint[];
  /** False when some endpoints may be missing (unlinked source, unknown name). */
  endpoints_complete: boolean;
}

export interface LaunchFile {
  root: string;
  /** True when some launch content could not be interpreted. */
  partial: boolean;
  nodes: Node[];
}

export interface Graph {
  launch_files: LaunchFile[];
}

export interface ParamSection {
  node: string;
  at: At;
  params: Param[];
}

export interface ParamFile {
  path: string;
  sections: ParamSection[];
}

export interface Dependency {
  name: string;
  kind: DependKind;
  at: At;
}

export interface Manifest {
  path: string;
  name: string;
  dir: string;
  build_type: BuildType;
  depends: Dependency[];
}

/** What rosfix sends on stdin. */
export interface Input<Options = Record<string, unknown>> {
  protocol: 1;
  plugin: string;
  rosfix?: string;
  options: Options;
  files: File[];
  graph: Graph;
  /** With `include = ["params"]`. */
  params?: ParamFile[];
  /** With `include = ["manifests"]`. */
  manifests?: Manifest[];
}

export interface RuleInfo {
  id: string;
  summary: string;
  severity?: Severity;
  url?: string;
}

export interface TextEdit {
  path: string;
  line: number;
  column: number;
  end_line: number;
  end_column: number;
  text: string;
}

export const PROTOCOL: 1;
export const MAX_RELATED: number;
export const MAX_LOG_LINES: number;
export const MAX_LOG_CHARS: number;

export class PluginError extends Error {}

export class Fix {
  constructor(description: string);
  readonly description: string;
  readonly edits: TextEdit[];
  /** Replace the text from `start` up to (not including) `end`; same location twice inserts. */
  replace(start: At, end: At, text: string): this;
  toJSON(): { description: string; edits: TextEdit[] };
}

export class Finding {
  constructor(path: string, rule: string, message: string);
  /** A finding at a location such as `node.declared_at` or a result of `find`. */
  static on(at: At, rule: string, message: string): Finding;
  readonly path: string;
  readonly rule: string;
  readonly message: string;
  readonly line?: number;
  readonly column?: number;
  readonly severity?: Severity;
  readonly helpText?: string;
  readonly relatedLocations: Array<{ path: string; line?: number; column?: number; message: string }>;
  readonly suggestedFix?: Fix;
  at(line: number, column: number): this;
  atLine(line: number): this;
  withSeverity(s: Severity): this;
  help(text: string): this;
  /** At most 10; `at` may be a plain path for a whole file. */
  related(at: At | string, message: string): this;
  fix(fix: Fix): this;
  key(): string;
  toJSON(): Record<string, unknown>;
}

export type Rule = (input: Input<any>) => Iterable<Finding>;

export function ruleInfo(
  id: string,
  summary: string,
  opts?: { severity?: Severity; url?: string },
): RuleInfo;
export function log(message: unknown): void;

export function atOffset(file: File, index: number): At;
export function find(file: File, needle: string): At[];
export function matches(file: File, regex: RegExp): Array<{ at: At; end: At; match: RegExpMatchArray }>;
export function lines(file: File): Array<[number, string]>;
export function lineText(file: File, n: number): string | undefined;

export function nodes(input: Input<any>): Node[];
export function param(node: Node, name: string): Param | undefined;
export function isComplete(launchFile: LaunchFile): boolean;
export interface Side {
  node: Node;
  endpoint: Endpoint;
}
export function topics(launchFile: LaunchFile): Array<{ name: string; publishers: Side[]; subscriptions: Side[] }>;
export function services(launchFile: LaunchFile): Array<{ name: string; servers: Side[]; clients: Side[] }>;
export function actions(launchFile: LaunchFile): Array<{ name: string; servers: Side[]; clients: Side[] }>;

export function parseInput(jsonText: string): Input<any>;
export function evaluate(input: Input<any>, rule: Rule): Finding[];
export function check(jsonText: string, rule: Rule, rules?: RuleInfo[]): string;
