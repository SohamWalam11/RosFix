import type {
  At,
  Durability,
  EndpointKind,
  FileKind,
  Finding,
  Implementation,
  Input,
  NodeKind,
  Reliability,
  Rule,
  RuleInfo,
} from "./index.js";

export class EndpointSpec {
  constructor(kind: EndpointKind, name: string);
  static publisher(name: string): EndpointSpec;
  static subscription(name: string): EndpointSpec;
  static serviceServer(name: string): EndpointSpec;
  static serviceClient(name: string): EndpointSpec;
  static actionServer(name: string): EndpointSpec;
  static actionClient(name: string): EndpointSpec;
  msgType(t: string): this;
  reliability(r: Reliability): this;
  durability(d: Durability): this;
  depth(n: number): this;
  keepAll(on?: boolean): this;
  at(location: At): this;
}

export class NodeSpec {
  constructor(pkg: string, executable: string);
  kind(k: NodeKind): this;
  name(n: string): this;
  namespace(ns: string): this;
  declaredAt(location: At): this;
  implementation(i: Implementation): this;
  endpointsComplete(on: boolean): this;
  param(name: string, value: unknown, raw?: string | null): this;
  remap(from: string, to: string): this;
  endpoint(e: EndpointSpec): this;
}

export class InputBuilder {
  plugin(name: string): this;
  rosfixVersion(v: string): this;
  option(key: string, value: unknown): this;
  file(path: string, kind: FileKind, text: string): this;
  launchRoot(path: string): this;
  partial(on?: boolean): this;
  node(n: NodeSpec): this;
  extra(key: string, value: unknown): this;
  toObject(): Input;
  json(): string;
  check(rule: Rule): Finding[];
  output(rule: Rule, rules?: RuleInfo[]): { findings: unknown[]; rules?: RuleInfo[]; log?: string[] };
}

export function summary(findings: Iterable<Finding>): string[];
