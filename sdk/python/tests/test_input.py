import json

import pytest

from rosfix_plugin import (
    At,
    BuildType,
    DependKind,
    Durability,
    EndpointKind,
    FileKind,
    Implementation,
    InputError,
    NodeKind,
    Reliability,
    parse_input,
)

# Input exactly as rosfix writes it, plus fields and enum values this SDK does not know.
INPUT = r"""{"protocol":1,"plugin":"t","rosfix":"0.9.0","options":{"max":3,"names":["a"]},
"files":[{"path":"a.yaml","kind":"param_yaml","text":"x: 1"},{"path":"z.foo","kind":"brand_new_kind","text":"","mtime":7}],
"graph":{"launch_files":[{"root":"l.py","partial":false,"nodes":[{"kind":"node","package":"p","executable":"e",
"name":null,"namespace":"/","fq_name":null,"declared_at":{"path":"l.py","line":3,"column":9},
"implementation":"external","parameters":[{"name":"rate","value":5,"raw":null,"at":{"path":"l.py","line":3,"column":40}},
{"name":"rate","value":{"nested":[1,2]},"raw":null,"at":{"path":"p.yaml","line":2,"column":5}}],
"remaps":[{"from":"/a","to":"/b"}],"endpoints":[{"kind":"publisher","name":"/scan","type":null,
"qos":{"reliability":"best_effort","durability":null,"depth":5,"keep_all":false,"deadline_ms":10},"at":{"path":"n.cpp","line":7,"column":3}},
{"kind":"telepathy","name":"/x","type":"m/msg/X","qos":{"reliability":"quantum","durability":"forever","depth":null,"keep_all":true},
"at":{"path":"n.cpp","line":8,"column":3}}],
"endpoints_complete":false,"added_later":true},
{"kind":"teleported_node","package":null,"executable":null,"name":"n2","namespace":"/r","fq_name":"/r/n2",
"declared_at":{"path":"l.py","line":5,"column":1},"implementation":"psychic","parameters":[],"remaps":[],"endpoints":[],
"endpoints_complete":true}]}]},
"params":[{"path":"p.yaml","sections":[{"node":"/**","at":{"path":"p.yaml","line":1,"column":1},
"params":[{"name":"rate","value":2.5,"raw":null,"at":{"path":"p.yaml","line":3,"column":11}}]}]}],
"manifests":[{"path":"p/package.xml","name":"p","dir":"p","build_type":"ament_cmake",
"depends":[{"name":"rclcpp","kind":"depend","at":{"path":"p/package.xml","line":9,"column":3}},
{"name":"x","kind":"weird_depend","at":{"path":"p/package.xml","line":10,"column":3}}]}],
"future_top_level":{"anything":true}}"""


def test_parses_every_field():
    inp = parse_input(json.loads(INPUT))
    assert inp.protocol == 1 and inp.plugin == "t" and inp.rosfix == "0.9.0"
    assert inp.options == {"max": 3, "names": ["a"]}
    assert [f.path for f in inp.files_of_kind(FileKind.PARAM_YAML)] == ["a.yaml"]
    assert inp.files[1].kind == "brand_new_kind"
    assert not FileKind.known(inp.files[1].kind)

    lf = inp.graph.launch_files[0]
    n = lf.nodes[0]
    assert n.kind == NodeKind.NODE and n.kind == "node"
    assert n.implementation == Implementation.EXTERNAL
    assert n.name is None and n.declared_at == At("l.py", 3, 9)
    assert n.param("rate").value == {"nested": [1, 2]}  # last source wins
    assert n.param("missing") is None
    assert n.remaps[0].from_ == "/a" and n.remaps[0].to == "/b"
    e = n.endpoints[0]
    assert e.kind == EndpointKind.PUBLISHER and e.is_topic()
    assert e.msg_type is None
    assert e.qos.reliability == Reliability.BEST_EFFORT and e.qos.depth == 5
    assert e.qos.durability is None and e.qos.keep_all is False

    odd = n.endpoints[1]
    assert odd.kind == "telepathy" and not (odd.is_topic() or odd.is_service() or odd.is_action())
    assert odd.qos.reliability == "quantum" and odd.qos.durability == "forever"
    assert odd.qos.reliability != Durability.VOLATILE

    n2 = lf.nodes[1]
    assert n2.kind == "teleported_node" and n2.implementation == "psychic"
    assert n2.package is None and n2.fq_name == "/r/n2"

    pf = inp.params[0]
    assert pf.sections[0].node == "/**"
    assert pf.sections[0].params[0].value == 2.5

    m = inp.manifests[0]
    assert m.build_type == BuildType.AMENT_CMAKE
    assert m.depends[0].kind == DependKind.DEPEND
    assert m.depends[1].kind == "weird_depend"

    assert inp.raw["future_top_level"] == {"anything": True}


def test_minimal_input_without_new_fields():
    inp = parse_input({"protocol": 1, "plugin": "t", "files": []})
    assert inp.graph.launch_files == [] and inp.graph.nodes() == []
    assert inp.options == {} and inp.params == [] and inp.manifests == []
    assert inp.rosfix is None


def test_null_options_and_graph_are_defaults():
    inp = parse_input({"protocol": 1, "plugin": "t", "files": [], "graph": None, "options": None})
    assert inp.options == {} and inp.graph.launch_files == []


@pytest.mark.parametrize("protocol", [0, 2, 99])
def test_rejects_other_protocols(protocol):
    with pytest.raises(InputError, match=f"protocol {protocol}, this plugin supports 1"):
        parse_input({"protocol": protocol, "plugin": "t", "files": []})


@pytest.mark.parametrize(
    "data, message",
    [
        ([], "input: expected an object"),
        ({"plugin": "t"}, "missing field `protocol`"),
        ({"protocol": "1", "plugin": "t"}, "input.protocol: expected an integer"),
        ({"protocol": True, "plugin": "t"}, "input.protocol: expected an integer"),
        ({"protocol": 1, "plugin": "t", "files": [{"path": "a", "kind": "x"}]}, r"input.files\[0\]: missing field `text`"),
        ({"protocol": 1, "plugin": "t", "files": {}}, "input.files: expected an array"),
    ],
)
def test_malformed_input_names_the_field(data, message):
    with pytest.raises(InputError, match=message):
        parse_input(data)
