import pytest

from rosfix_plugin import (
    At,
    EndpointKind,
    FileKind,
    Finding,
    Implementation,
    NodeKind,
    PluginError,
    Reliability,
)
from rosfix_plugin.testing import EndpointSpec, InputBuilder, NodeSpec, summary


def system():
    return (
        InputBuilder()
        .node(
            NodeSpec("cam", "driver").name("driver").namespace("robot/")
            .endpoint(EndpointSpec.publisher("/robot/scan").msg_type("sensor_msgs/msg/LaserScan")
                      .reliability(Reliability.BEST_EFFORT).depth(5))
            .endpoint(EndpointSpec.service_server("/robot/reset"))
            .endpoint(EndpointSpec.action_server("/robot/move"))
        )
        .node(
            NodeSpec("nav", "planner").name("planner")
            .endpoint(EndpointSpec.subscription("/robot/scan").reliability("reliable"))
            .endpoint(EndpointSpec.subscription("/a_topic"))
            .endpoint(EndpointSpec.service_client("/robot/reset"))
            .endpoint(EndpointSpec.action_client("/robot/move").at(At("nav/x.py", 4, 2)))
        )
        .build()
    )


def test_topics_services_actions():
    lf = system().graph.launch_files[0]
    assert [t.name for t in lf.topics()] == ["/a_topic", "/robot/scan"]
    scan = lf.topic("/robot/scan")
    (pub_node, pub), = scan.publishers
    (sub_node, sub), = scan.subscriptions
    assert pub_node.fq_name == "/robot/driver" and pub.qos.reliability == Reliability.BEST_EFFORT
    assert pub.msg_type == "sensor_msgs/msg/LaserScan" and pub.qos.depth == 5
    assert pub.at == At("cam/src/driver.cpp", 1, 1)
    assert sub_node.fq_name == "/planner" and sub.qos.reliability == "reliable"
    assert lf.topic("/nope") is None

    (svc,) = lf.services()
    assert svc.name == "/robot/reset" and len(svc.servers) == 1 and len(svc.clients) == 1
    assert lf.service("/robot/reset") == svc
    (act,) = lf.actions()
    assert act.servers[0][1].kind == EndpointKind.ACTION_SERVER
    assert act.clients[0][1].at == At("nav/x.py", 4, 2)
    assert lf.action("/robot/move") == act

    assert lf.node("/robot/driver").executable == "driver"
    assert lf.node("/driver") is None
    assert len(lf.endpoints()) == 7
    assert lf.is_complete()


def test_completeness():
    b = InputBuilder().node(NodeSpec("p", "e").implementation(Implementation.EXTERNAL))
    lf = b.build().graph.launch_files[0]
    assert lf.nodes[0].endpoints_complete is False and not lf.is_complete()
    lf = InputBuilder().node(NodeSpec("p", "e")).partial().build().graph.launch_files[0]
    assert not lf.is_complete()


def test_empty_builder_sends_no_launch_files():
    assert InputBuilder().build().graph.launch_files == []
    assert len(InputBuilder().partial().build().graph.launch_files) == 1


def unnamed(inp):
    return [
        Finding.on(n.declared_at, "node-unnamed", "name the node")
        for n in inp.graph.nodes()
        if n.name is None and n.kind != NodeKind.CONTAINER
    ]


def test_check_and_summary():
    findings = (
        InputBuilder()
        .node(NodeSpec("cam", "driver"))
        .node(NodeSpec("cam", "viewer").name("viewer"))
        .node(NodeSpec("c", "container").kind(NodeKind.CONTAINER))
        .node(NodeSpec("cam", "x").declared_at(At("other.py", 7, 3)))
        .check(unnamed)
    )
    assert summary(findings) == [
        "pkg/launch/test.launch.py:1:1 node-unnamed",
        "other.py:7:3 node-unnamed",
    ]
    assert summary([Finding("a", "r", "m"), Finding("a", "r", "m").at_line(3)]) == ["a r", "a:3 r"]


def test_builder_options_files_params_and_extra_fields():
    b = (
        InputBuilder()
        .plugin("mine")
        .rosfix_version("1.2.3")
        .option("limit", 4)
        .file("p/package.xml", FileKind.MANIFEST, "<package/>")
        .launch_root("p/launch/a.launch.xml")
        .node(NodeSpec("p", "e").param("rate", 1).param("rate", 2.0, raw=None).remap("/a", "/b"))
        .extra("manifests", [{"path": "p/package.xml", "name": "p", "dir": "p", "build_type": "brand_new", "depends": []}])
        .extra("unknown_future_field", [1, 2])
    )
    inp = b.build()
    assert (inp.plugin, inp.rosfix, inp.options) == ("mine", "1.2.3", {"limit": 4})
    assert inp.files_of_kind(FileKind.MANIFEST)[0].text == "<package/>"
    assert inp.file("p/package.xml") is not None and inp.file("nope") is None
    node = inp.graph.nodes()[0]
    assert node.declared_at == At("p/launch/a.launch.xml", 1, 1)
    assert node.param("rate").value == 2.0
    assert node.remaps[0].to == "/b"
    assert inp.manifests[0].build_type == "brand_new"


def test_check_raises_plugin_error_like_run():
    def boom(_):
        return {}["missing"]

    with pytest.raises(PluginError, match=r"plugin raised KeyError: 'missing' at test_graph_and_testing\.py:\d+"):
        InputBuilder().check(boom)


def test_check_dedupes():
    findings = InputBuilder().check(lambda _: [Finding("a", "r", "1"), Finding("a", "r", "2")])
    assert [f.message for f in findings] == ["1"]


def test_output_matches_run():
    out = InputBuilder().node(NodeSpec("p", "e")).output(unnamed)
    assert out == {"findings": [{"path": "pkg/launch/test.launch.py", "line": 1, "column": 1,
                                 "rule": "node-unnamed", "message": "name the node"}]}
