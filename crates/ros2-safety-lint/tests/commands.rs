//! End-to-end tests of the subcommand interface: routing between the old flags and the
//! commands, and the commands that do not analyse a workspace for findings (graph, rules,
//! explain, baseline, init, doctor, migrate, docs).

use std::path::Path;
use std::process::Command;

fn run(args: &[&str], env: &[(&str, &str)]) -> (i32, String, String) {
    let mut c = Command::new(env!("CARGO_BIN_EXE_rosfix"));
    c.args(args)
        .env("ROSFIX_NO_HISTORY", "1")
        .env_remove("ROS_DISTRO")
        .env_remove("AMENT_PREFIX_PATH")
        .env_remove("RMW_IMPLEMENTATION")
        .env_remove("ROS_DOMAIN_ID")
        .env_remove("ROS_LOCALHOST_ONLY")
        .env_remove("ROS_AUTOMATIC_DISCOVERY_RANGE")
        .env_remove("CYCLONEDDS_URI")
        .env_remove("FASTRTPS_DEFAULT_PROFILES_FILE")
        .env_remove("FASTDDS_DEFAULT_PROFILES_FILE");
    for (k, v) in env {
        c.env(k, v);
    }
    let out = c.output().unwrap();
    (
        out.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

fn workspace() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let files: &[(&str, &str)] = &[
        (
            "demo/package.xml",
            "<package format=\"3\">\n  <name>demo</name>\n  <depend>rclcpp</depend>\n  <depend>std_msgs</depend>\n</package>\n",
        ),
        (
            "demo/CMakeLists.txt",
            "project(demo)\nfind_package(rclcpp REQUIRED)\nfind_package(std_msgs REQUIRED)\nadd_executable(talker src/talker.cpp)\nadd_executable(listener src/listener.cpp)\ninstall(TARGETS talker listener DESTINATION lib/${PROJECT_NAME})\ninstall(DIRECTORY launch config DESTINATION share/${PROJECT_NAME})\nament_package()\n",
        ),
        (
            "demo/src/talker.cpp",
            "#include <rclcpp/rclcpp.hpp>\n#include <std_msgs/msg/string.hpp>\nclass Talker : public rclcpp::Node {\npublic:\n  Talker() : Node(\"talker\") {\n    declare_parameter(\"rate\", 1.0);\n    pub_ = create_publisher<std_msgs::msg::String>(\"chatter\", 10);\n    timer_ = create_wall_timer(std::chrono::milliseconds(250), [this]() {});\n  }\n  rclcpp::Publisher<std_msgs::msg::String>::SharedPtr pub_;\n  rclcpp::TimerBase::SharedPtr timer_;\n};\n",
        ),
        (
            "demo/src/listener.cpp",
            "#include <rclcpp/rclcpp.hpp>\n#include <std_msgs/msg/string.hpp>\nclass Listener : public rclcpp::Node {\npublic:\n  Listener() : Node(\"listener\") {\n    sub_ = create_subscription<std_msgs::msg::String>(\"chatter\", 10, [](std_msgs::msg::String::SharedPtr) {});\n  }\n  rclcpp::Subscription<std_msgs::msg::String>::SharedPtr sub_;\n};\n",
        ),
        (
            "demo/config/talker.yaml",
            "talker:\n  ros__parameters:\n    rate: 2\n",
        ),
        (
            "demo/launch/demo.launch.xml",
            "<launch>\n  <node pkg=\"demo\" exec=\"talker\">\n    <param from=\"$(find-pkg-share demo)/config/talker.yaml\"/>\n  </node>\n  <node pkg=\"demo\" exec=\"listener\" name=\"say &quot;hi&quot;\"/>\n</launch>\n",
        ),
    ];
    for (rel, text) in files {
        let p = dir.path().join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text).unwrap();
    }
    dir
}

fn p(d: &Path) -> &str {
    d.to_str().unwrap()
}

#[test]
fn bare_path_and_check_command_give_the_same_report() {
    let ws = workspace();
    let a = run(
        &[p(ws.path()), "--no-ros", "--no-color", "--format", "json"],
        &[],
    );
    let b = run(
        &[
            "check",
            p(ws.path()),
            "--no-ros",
            "--no-color",
            "--format",
            "json",
        ],
        &[],
    );
    assert_eq!(a.0, b.0);
    let strip = |s: &str| {
        let mut v: serde_json::Value = serde_json::from_str(s).unwrap();
        v["timings_ms"] = serde_json::Value::Null;
        for a in v["agents"].as_array_mut().unwrap() {
            a["micros"] = serde_json::Value::Null;
        }
        v
    };
    assert_eq!(strip(&a.1), strip(&b.1));
    assert!(a.1.contains("\"P004\""), "{}", a.1);
}

#[test]
fn rdjson_carries_verified_fixes_as_suggestions() {
    let ws = workspace();
    let (_, out, _) = run(
        &[
            "check",
            p(ws.path()),
            "--no-ros",
            "--format",
            "rdjson",
            "--fail-on",
            "never",
        ],
        &[],
    );
    let v: serde_json::Value = serde_json::from_str(&out).unwrap();
    assert_eq!(v["source"]["name"], "rosfix");
    let d = v["diagnostics"]
        .as_array()
        .unwrap()
        .iter()
        .find(|d| d["code"]["value"] == "P004")
        .unwrap_or_else(|| panic!("{out}"));
    assert_eq!(d["location"]["path"], "demo/config/talker.yaml");
    assert_eq!(d["location"]["range"]["start"]["line"], 3);
    let s = &d["suggestions"][0];
    assert_eq!(s["text"], "2.0", "{out}");
    assert_eq!(
        (
            s["range"]["start"]["column"].as_u64(),
            s["range"]["end"]["column"].as_u64()
        ),
        (Some(11), Some(12))
    );
}

#[test]
fn gitlab_code_quality_report() {
    let ws = workspace();
    let (_, out, _) = run(
        &[
            "check",
            p(ws.path()),
            "--no-ros",
            "--format",
            "gitlab",
            "--fail-on",
            "never",
        ],
        &[],
    );
    let v: serde_json::Value = serde_json::from_str(&out).unwrap();
    let items = v.as_array().unwrap();
    let d = items
        .iter()
        .find(|d| d["check_name"] == "P004")
        .unwrap_or_else(|| panic!("{out}"));
    assert_eq!(d["location"]["path"], "demo/config/talker.yaml");
    assert_eq!(d["location"]["lines"]["begin"], 3);
    assert!(["info", "minor", "major"].contains(&d["severity"].as_str().unwrap()));
    let mut fps: Vec<&str> = items
        .iter()
        .map(|d| d["fingerprint"].as_str().unwrap())
        .collect();
    let n = fps.len();
    fps.sort();
    fps.dedup();
    assert_eq!(fps.len(), n, "GitLab needs one fingerprint per issue");
}

#[test]
fn schema_lists_declared_parameters_and_maps_param_files() {
    let ws = workspace();
    let (code, out, err) = run(
        &["schema", p(ws.path()), "--no-ros", "--node", "talker"],
        &[],
    );
    assert_eq!(code, 0, "{err}");
    let v: serde_json::Value = serde_json::from_str(&out).unwrap();
    assert_eq!(v["properties"]["talker"]["$ref"], "#/definitions/node");
    assert_eq!(v["properties"]["/talker"]["$ref"], "#/definitions/node");
    let params = &v["definitions"]["node"]["properties"]["ros__parameters"];
    assert_eq!(params["properties"]["rate"]["type"], "number", "{out}");
    assert_eq!(params["properties"]["use_sim_time"]["type"], "boolean");
    // The talker's parameter list is complete: an unknown scalar name is rejected.
    assert_eq!(params["additionalProperties"], false, "{out}");

    let dir = ws.path().join("schemas");
    let (code, out, err) = run(&["schema", p(ws.path()), "--no-ros", "-o", p(&dir)], &[]);
    assert_eq!(code, 0, "{err}");
    assert!(dir.join("talker.schema.json").is_file(), "{err}");
    let s: serde_json::Value = serde_json::from_str(&out).unwrap();
    assert_eq!(
        s["yaml.schemas"]["schemas/talker.schema.json"][0], "demo/config/talker.yaml",
        "{out}"
    );

    let (code, _, _) = run(&["schema", p(ws.path()), "--no-ros", "--node", "nope"], &[]);
    assert_eq!(code, 1);
}

#[test]
fn sarif_merge_keeps_one_run_per_tool() {
    let ws = workspace();
    let d = ws.path();
    let r = d.join("rosfix.sarif");
    run(
        &[
            "check",
            p(d),
            "--no-ros",
            "--format",
            "sarif",
            "-o",
            p(&r),
            "--fail-on",
            "never",
        ],
        &[],
    );
    let ct = d.join("ct.txt");
    let cpp = d.join("demo/src/talker.cpp");
    std::fs::write(
        &ct,
        format!(
            "{}:7:5: warning: use auto [modernize-use-auto]
2 warnings generated.
",
            cpp.display()
        ),
    )
    .unwrap();
    let urdf_out = d.join("urdf.txt");
    std::fs::write(
        &urdf_out,
        "Error:   No link elements found in urdf file
",
    )
    .unwrap();
    let out = d.join("all.sarif");
    let (code, _, err) = run(
        &[
            "sarif",
            "merge",
            p(&r),
            &format!("clang-tidy={}", ct.display()),
            &format!("check_urdf={}@demo/robot.urdf", urdf_out.display()),
            "--root",
            p(d),
            "-o",
            p(&out),
        ],
        &[],
    );
    assert_eq!(code, 0, "{err}");
    let v: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&out).unwrap()).unwrap();
    let runs = v["runs"].as_array().unwrap();
    let names: Vec<&str> = runs
        .iter()
        .map(|r| r["tool"]["driver"]["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["rosfix", "clang-tidy", "check_urdf"]);
    let ctr = &runs[1]["results"][0];
    assert_eq!(ctr["ruleId"], "modernize-use-auto");
    assert_eq!(
        ctr["locations"][0]["physicalLocation"]["artifactLocation"]["uri"],
        "demo/src/talker.cpp"
    );
    assert_eq!(runs[1]["results"].as_array().unwrap().len(), 1);
    assert_eq!(runs[2]["results"][0]["level"], "error");
    // The same tool twice would be merged by code scanning: refused.
    let (code, _, err) = run(&["sarif", "merge", p(&r), p(&r)], &[]);
    assert_ne!(code, 0);
    assert!(err.contains("appears twice"), "{err}");
}

/// Runs `rosfix mcp` with one JSON-RPC message per line; returns the replies by id.
fn mcp_session(args: &[&str], msgs: &[serde_json::Value]) -> Vec<serde_json::Value> {
    use std::io::Write as _;
    let mut c = Command::new(env!("CARGO_BIN_EXE_rosfix"));
    c.arg("mcp")
        .args(args)
        .env_remove("ROS_DISTRO")
        .env_remove("AMENT_PREFIX_PATH")
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped());
    let mut child = c.spawn().unwrap();
    let mut input = String::new();
    for m in msgs {
        input.push_str(&m.to_string());
        input.push('\n');
    }
    child
        .stdin
        .take()
        .unwrap()
        .write_all(input.as_bytes())
        .unwrap();
    let out = child.wait_with_output().unwrap();
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect()
}

#[test]
fn mcp_server_lists_tools_and_answers_calls() {
    use serde_json::json;
    let ws = workspace();
    let call = |id: u64, name: &str, args: serde_json::Value| json!({"jsonrpc": "2.0", "id": id, "method": "tools/call", "params": {"name": name, "arguments": args}});
    let r = mcp_session(
        &[p(ws.path()), "--no-ros"],
        &[
            json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {"protocolVersion": "2025-03-26", "capabilities": {}, "clientInfo": {"name": "t", "version": "0"}}}),
            json!({"jsonrpc": "2.0", "method": "notifications/initialized"}),
            json!({"jsonrpc": "2.0", "id": 2, "method": "tools/list"}),
            call(3, "check", json!({"rule": "P004"})),
            call(4, "explain", json!({"rule": "p004"})),
            call(5, "fix_preview", json!({})),
            call(6, "fix_apply", json!({})),
            json!({"jsonrpc": "2.0", "id": 7, "method": "resources/read", "params": {"uri": "rosfix://rules"}}),
            json!({"jsonrpc": "2.0", "id": 8, "method": "no/such"}),
            call(9, "why", json!({"node": "talker", "param": "rate"})),
        ],
    );
    // One reply per request; the notification gets none.
    assert_eq!(r.len(), 9, "{r:#?}");
    let by = |id: u64| r.iter().find(|m| m["id"] == id).unwrap();
    assert_eq!(by(1)["result"]["protocolVersion"], "2025-03-26");
    let names: Vec<&str> = by(2)["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["name"].as_str().unwrap())
        .collect();
    assert_eq!(
        names,
        [
            "check",
            "explain",
            "explain_finding",
            "why",
            "graph",
            "topic",
            "node",
            "verify_edit",
            "diff",
            "drift",
            "check_bag",
            "triage_log",
            "schema",
            "migrate",
            "doctor",
            "fix_preview"
        ]
    );
    let text = |id: u64| {
        by(id)["result"]["content"][0]["text"]
            .as_str()
            .unwrap()
            .to_string()
    };
    let findings: serde_json::Value = serde_json::from_str(&text(3)).unwrap();
    let rules: Vec<&str> = findings["diagnostics"]
        .as_array()
        .unwrap()
        .iter()
        .map(|d| d["rule"].as_str().unwrap())
        .collect();
    assert!(
        !rules.is_empty() && rules.iter().all(|r| *r == "P004"),
        "{rules:?}"
    );
    assert!(text(4).starts_with("P004 "), "{}", text(4));
    assert!(text(5).contains("+    rate: 2.0"), "{}", text(5));
    assert_eq!(by(6)["result"]["isError"], true);
    assert!(text(6).contains("--allow-write"));
    assert!(
        by(7)["result"]["contents"][0]["text"]
            .as_str()
            .unwrap()
            .contains("| P003 |")
    );
    assert_eq!(by(8)["error"]["code"], -32601);
    assert!(text(9).contains("rate"), "{}", text(9));
    // Nothing was written without --allow-write.
    let yaml = std::fs::read_to_string(ws.path().join("demo/config/talker.yaml")).unwrap();
    assert!(yaml.contains("rate: 2\n"));

    // With --allow-write, fix_apply is offered and writes the verified fix.
    let r = mcp_session(
        &[p(ws.path()), "--no-ros", "--allow-write"],
        &[call(1, "fix_apply", json!({}))],
    );
    assert_eq!(r[0]["result"]["isError"], false, "{r:#?}");
    let yaml = std::fs::read_to_string(ws.path().join("demo/config/talker.yaml")).unwrap();
    assert!(yaml.contains("rate: 2.0"), "{yaml}");
}

/// The `_meta` a 2026-07-28 client sends with every request.
fn modern_meta(caps: serde_json::Value) -> serde_json::Value {
    serde_json::json!({
        "io.modelcontextprotocol/protocolVersion": "2026-07-28",
        "io.modelcontextprotocol/clientInfo": {"name": "t", "version": "0"},
        "io.modelcontextprotocol/clientCapabilities": caps,
    })
}

/// Prompts: listed in both protocol eras, filled with their arguments, and refused with
/// invalid params when unknown or missing a required argument.
#[test]
fn mcp_prompts_guide_the_model_through_the_tools() {
    use serde_json::json;
    let ws = workspace();
    let meta = modern_meta(json!({}));
    let get = |id: u64, name: &str, args: serde_json::Value| json!({"jsonrpc": "2.0", "id": id, "method": "prompts/get", "params": {"name": name, "arguments": args, "_meta": meta}});
    let r = mcp_session(
        &[p(ws.path()), "--no-ros"],
        &[
            json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {"protocolVersion": "2025-11-25", "capabilities": {}, "clientInfo": {"name": "t", "version": "0"}}}),
            json!({"jsonrpc": "2.0", "id": 2, "method": "prompts/list"}),
            json!({"jsonrpc": "2.0", "id": 3, "method": "prompts/list", "params": {"_meta": meta}}),
            get(
                4,
                "fix_finding",
                json!({"rule": "P004", "file": "params.yaml"}),
            ),
            get(
                5,
                "trace_parameter",
                json!({"node": "/talker", "path": "ws"}),
            ),
            get(6, "fix_finding", json!({})),
            get(7, "no_such_prompt", json!({})),
            get(8, "review_workspace", json!({})),
        ],
    );
    let by = |id: u64| r.iter().find(|m| m["id"] == id).unwrap();
    assert!(by(1)["result"]["capabilities"]["prompts"].is_object());
    let names: Vec<&str> = by(2)["result"]["prompts"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["name"].as_str().unwrap())
        .collect();
    assert_eq!(
        names,
        [
            "review_workspace",
            "fix_finding",
            "trace_parameter",
            "explain_log",
            "plan_migration"
        ]
    );
    // The modern list is cacheable.
    assert_eq!(by(3)["result"]["resultType"], "complete");
    assert!(by(3)["result"]["ttlMs"].is_u64());
    let text = |id: u64| {
        by(id)["result"]["messages"][0]["content"]["text"]
            .as_str()
            .unwrap()
            .to_string()
    };
    let fix = text(4);
    assert!(
        fix.contains("rule P004 in files matching `params.yaml`"),
        "{fix}"
    );
    assert!(
        fix.contains("`explain_finding` with `rule: \"P004\"` and `file: \"params.yaml\"`"),
        "{fix}"
    );
    assert!(fix.contains("`verify_edit`"), "{fix}");
    assert_eq!(by(4)["result"]["messages"][0]["role"], "user");
    let trace = text(5);
    assert!(
        trace.contains("the parameters of node `/talker` in the workspace at `ws`"),
        "{trace}"
    );
    assert!(!trace.contains("`param:"), "{trace}");
    assert_eq!(by(6)["error"]["code"], -32602);
    assert!(
        by(6)["error"]["message"]
            .as_str()
            .unwrap()
            .contains("`rule`")
    );
    assert_eq!(by(7)["error"]["code"], -32602);
    assert!(text(8).contains("Call `check`"));
}

/// 2026-07-28: no handshake, `server/discover`, version errors, `resultType` and cache
/// fields, and the resource-not-found code; old clients still get the legacy answers.
#[test]
fn mcp_server_speaks_the_2026_protocol() {
    use serde_json::json;
    let ws = workspace();
    let meta = modern_meta(json!({}));
    let r = mcp_session(
        &[p(ws.path()), "--no-ros"],
        &[
            json!({"jsonrpc": "2.0", "id": 1, "method": "server/discover", "params": {"_meta": meta}}),
            json!({"jsonrpc": "2.0", "id": 2, "method": "tools/list", "params": {"_meta": meta}}),
            json!({"jsonrpc": "2.0", "id": 3, "method": "tools/list", "params": {"_meta": {"io.modelcontextprotocol/protocolVersion": "1900-01-01", "io.modelcontextprotocol/clientCapabilities": {}}}}),
            json!({"jsonrpc": "2.0", "id": 4, "method": "tools/list", "params": {"_meta": {"io.modelcontextprotocol/protocolVersion": "2026-07-28"}}}),
            json!({"jsonrpc": "2.0", "id": 5, "method": "resources/read", "params": {"uri": "rosfix://nope", "_meta": meta}}),
            json!({"jsonrpc": "2.0", "id": 6, "method": "resources/read", "params": {"uri": "rosfix://nope"}}),
            json!({"jsonrpc": "2.0", "id": 7, "method": "tools/call", "params": {"name": "check", "arguments": {"rule": "P004"}, "_meta": meta}}),
            json!({"jsonrpc": "2.0", "id": 8, "method": "tools/call", "params": {"name": "no_such_tool", "arguments": {}, "_meta": meta}}),
            json!({"jsonrpc": "2.0", "id": 9, "method": "initialize", "params": {"protocolVersion": "2025-11-25", "capabilities": {}, "clientInfo": {"name": "t", "version": "0"}}}),
        ],
    );
    let by = |id: u64| r.iter().find(|m| m["id"] == id).unwrap();
    let d = &by(1)["result"];
    assert_eq!(d["resultType"], "complete");
    assert!(
        d["supportedVersions"]
            .as_array()
            .unwrap()
            .contains(&json!("2026-07-28"))
    );
    assert!(d["ttlMs"].as_u64().unwrap() > 0 && d["cacheScope"] == "public");
    assert_eq!(
        d["_meta"]["io.modelcontextprotocol/serverInfo"]["name"],
        "rosfix"
    );
    let list = &by(2)["result"];
    assert_eq!(list["resultType"], "complete");
    assert!(list["ttlMs"].is_u64());
    let tools = list["tools"].as_array().unwrap();
    // Every tool has an output schema; fix_apply is not offered (no --allow-write, and
    // this client cannot be asked).
    assert!(tools.iter().all(|t| t["outputSchema"]["type"] == "object"));
    assert!(tools.iter().all(|t| t["name"] != "fix_apply"));
    for name in [
        "verify_edit",
        "topic",
        "node",
        "explain_finding",
        "diff",
        "drift",
        "schema",
    ] {
        assert!(tools.iter().any(|t| t["name"] == name), "{name}");
    }
    assert_eq!(by(3)["error"]["code"], -32022);
    assert_eq!(by(3)["error"]["data"]["requested"], "1900-01-01");
    assert_eq!(by(4)["error"]["code"], -32602);
    assert_eq!(by(5)["error"]["code"], -32602);
    assert_eq!(by(6)["error"]["code"], -32002);
    let call = &by(7)["result"];
    assert_eq!(call["resultType"], "complete");
    let diags = call["structuredContent"]["diagnostics"].as_array().unwrap();
    assert!(!diags.is_empty() && diags.iter().all(|d| d["rule"] == "P004"));
    // The text content carries the same JSON, for clients without structured content.
    let text: serde_json::Value =
        serde_json::from_str(call["content"][0]["text"].as_str().unwrap()).unwrap();
    assert_eq!(
        text["diagnostics"],
        call["structuredContent"]["diagnostics"]
    );
    assert_eq!(by(8)["error"]["code"], -32602);
    assert_eq!(by(9)["result"]["protocolVersion"], "2025-11-25");
    assert!(by(9)["result"].get("resultType").is_none());
}

/// The query tools: topic, node, explain_finding, verify_edit, schema.
#[test]
fn mcp_query_tools_answer_about_the_workspace() {
    use serde_json::json;
    let ws = workspace();
    let call = |id: u64, name: &str, args: serde_json::Value| json!({"jsonrpc": "2.0", "id": id, "method": "tools/call", "params": {"name": name, "arguments": args}});
    let r = mcp_session(
        &[p(ws.path()), "--no-ros"],
        &[
            call(1, "node", json!({"name": "talker"})),
            call(2, "explain_finding", json!({"rule": "P004"})),
            call(
                3,
                "verify_edit",
                json!({"edits": [{"file": "demo/config/talker.yaml", "old_text": "rate: 2\n", "new_text": "rate: 2.0\n"}]}),
            ),
            call(
                4,
                "verify_edit",
                json!({"edits": [{"file": "demo/config/talker.yaml", "old_text": "no such text", "new_text": ""}]}),
            ),
            call(5, "schema", json!({"node": "talker"})),
            call(6, "node", json!({"name": "no_such_node"})),
        ],
    );
    let by = |id: u64| &r.iter().find(|m| m["id"] == id).unwrap()["result"];
    let node = &by(1)["structuredContent"];
    assert_eq!(by(1)["isError"], false, "{r:#?}");
    assert!(
        node["nodes"][0]["name"]
            .as_str()
            .unwrap()
            .ends_with("talker")
    );
    assert!(node["parameters"].as_array().is_some_and(|p| !p.is_empty()));
    let f = &by(2)["structuredContent"];
    assert_eq!(f["rule"]["rule"], "P004");
    assert!(
        f["fix"].as_str().unwrap().contains("+    rate: 2.0"),
        "{f:#?}"
    );
    let v = &by(3)["structuredContent"];
    assert!(
        v["fixed"]
            .as_array()
            .unwrap()
            .iter()
            .any(|d| d["rule"] == "P004"),
        "{v:#?}"
    );
    assert!(v["introduced"].as_array().unwrap().is_empty(), "{v:#?}");
    assert_eq!(by(4)["isError"], true);
    assert!(by(5)["structuredContent"]["schemas"][0]["schema"].is_object());
    assert_eq!(by(6)["isError"], true);
    // verify_edit wrote nothing.
    let yaml = std::fs::read_to_string(ws.path().join("demo/config/talker.yaml")).unwrap();
    assert!(yaml.contains("rate: 2\n"));
}

/// Without --allow-write, a client that can show forms gets fix_apply: the first call asks
/// which fixes to write; the retry with the user's answer writes them, and a stale answer
/// is asked again.
#[test]
fn mcp_fix_apply_asks_the_user_first() {
    use serde_json::json;
    let ws = workspace();
    let meta = modern_meta(json!({"elicitation": {"form": {}}}));
    let apply = |id: u64, extra: serde_json::Value| {
        let mut params = json!({"name": "fix_apply", "arguments": {}, "_meta": meta});
        for (k, v) in extra.as_object().unwrap() {
            params[k] = v.clone();
        }
        json!({"jsonrpc": "2.0", "id": id, "method": "tools/call", "params": params})
    };
    let r = mcp_session(
        &[p(ws.path()), "--no-ros"],
        &[
            json!({"jsonrpc": "2.0", "id": 1, "method": "tools/list", "params": {"_meta": meta}}),
            apply(2, json!({})),
        ],
    );
    assert!(
        r[0]["result"]["tools"]
            .as_array()
            .unwrap()
            .iter()
            .any(|t| t["name"] == "fix_apply")
    );
    let ask = &r[1]["result"];
    assert_eq!(ask["resultType"], "input_required", "{ask:#?}");
    let form = &ask["inputRequests"]["confirm_fixes"];
    assert_eq!(form["method"], "elicitation/create");
    let options = form["params"]["requestedSchema"]["properties"]["fixes"]["items"]["anyOf"]
        .as_array()
        .unwrap();
    assert!(
        options
            .iter()
            .any(|o| o["title"].as_str().unwrap().starts_with("P004"))
    );
    let state = ask["requestState"].as_str().unwrap().to_string();
    let yaml = || std::fs::read_to_string(ws.path().join("demo/config/talker.yaml")).unwrap();
    assert!(yaml().contains("rate: 2\n"), "asking wrote nothing");

    // Declined: nothing written. A forged state: asked again.
    let r = mcp_session(
        &[p(ws.path()), "--no-ros"],
        &[
            apply(
                1,
                json!({"inputResponses": {"confirm_fixes": {"action": "decline"}}, "requestState": state}),
            ),
            apply(
                2,
                json!({"inputResponses": {"confirm_fixes": {"action": "accept", "content": {"fixes": ["1"]}}}, "requestState": "other"}),
            ),
        ],
    );
    assert!(
        r[0]["result"]["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("declined")
    );
    assert_eq!(r[1]["result"]["resultType"], "input_required");
    assert!(yaml().contains("rate: 2\n"));

    // Accepted: the chosen fix is verified again and written.
    let all: Vec<String> = (1..=options.len()).map(|i| i.to_string()).collect();
    let r = mcp_session(
        &[p(ws.path()), "--no-ros"],
        &[apply(
            1,
            json!({"inputResponses": {"confirm_fixes": {"action": "accept", "content": {"fixes": all}}}, "requestState": state}),
        )],
    );
    let done = &r[0]["result"];
    assert_eq!(done["isError"], false, "{done:#?}");
    assert!(
        done["structuredContent"]["written"]
            .as_array()
            .unwrap()
            .iter()
            .any(|f| f.as_str().unwrap().ends_with("talker.yaml"))
    );
    assert!(yaml().contains("rate: 2.0"), "{}", yaml());
}

#[test]
fn drift_compares_files_with_a_param_dump() {
    let ws = workspace();
    let dump = ws.path().join("dump.yaml");
    // talker.yaml sets rate: 2; the running talker reports 5.0 and lacks nothing else;
    // /stray is not started by any launch file.
    std::fs::write(
        &dump,
        "/talker:\n  ros__parameters:\n    rate: 5.0\n    use_sim_time: false\n/stray:\n  ros__parameters:\n    x: 1\n",
    )
    .unwrap();
    let (code, out, err) = run(
        &[
            "drift",
            p(ws.path()),
            "--no-ros",
            "--params",
            p(&dump),
            "--format",
            "json",
        ],
        &[],
    );
    assert_eq!(code, 1, "{err}");
    let v: serde_json::Value = serde_json::from_str(&out).unwrap();
    let items = v.as_array().unwrap();
    let rate = items
        .iter()
        .find(|i| i["param"] == "rate")
        .unwrap_or_else(|| panic!("{out}"));
    assert_eq!(rate["kind"], "value_differs");
    assert_eq!(rate["live"], "5");
    assert!(
        rate["location"].as_str().unwrap().contains("talker.yaml"),
        "{out}"
    );
    assert!(
        items
            .iter()
            .any(|i| i["kind"] == "node_not_launched" && i["node"] == "/stray")
    );

    // The same value (2 written as 2.0) and a missing parameter the files set.
    std::fs::write(&dump, "/talker:\n  ros__parameters:\n    rate: 2.0\n").unwrap();
    let (code, out, _) = run(
        &["drift", p(ws.path()), "--no-ros", "--params", p(&dump)],
        &[],
    );
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("No drift"), "{out}");
    std::fs::write(
        &dump,
        "/talker:\n  ros__parameters:\n    use_sim_time: false\n",
    )
    .unwrap();
    let (code, out, _) = run(
        &["drift", p(ws.path()), "--no-ros", "--params", p(&dump)],
        &[],
    );
    assert_eq!(code, 1);
    assert!(
        out.contains("not applied") && out.contains("`rate`"),
        "{out}"
    );
}

#[test]
fn html_report_has_findings_agents_and_graph() {
    let ws = workspace();
    let out = ws.path().join("report.html");
    let (code, _, err) = run(&["report", p(ws.path()), "--no-ros", "-o", p(&out)], &[]);
    assert_eq!(code, 0, "{err}");
    let html = std::fs::read_to_string(&out).unwrap();
    assert!(html.starts_with("<!doctype html>"));
    assert!(
        html.contains("<h3>demo/config/talker.yaml</h3>") && html.contains(">P004<"),
        "{html}"
    );
    assert!(html.contains("<b>params</b>"), "agents table");
    assert!(
        html.contains("<pre class=\"mermaid\">flowchart LR"),
        "launch graph"
    );
    // Node names are escaped, not injected into the page.
    assert!(
        html.contains("say #quot;hi#quot;") && !html.contains("say \"hi\""),
        "{html}"
    );
}

#[test]
fn help_lists_commands_even_after_a_path() {
    for args in [&["--help"][..], &[".", "--help"][..]] {
        let (code, out, _) = run(args, &[]);
        assert_eq!(code, 0);
        for c in ["check", "fix", "graph", "init", "doctor", "migrate", "docs"] {
            assert!(out.contains(&format!("  {c} ")), "{c} missing in:\n{out}");
        }
        assert!(out.contains("rosfix [PATH] [OPTIONS]"));
    }
}

#[test]
fn rules_and_explain_match_the_old_flags() {
    assert_eq!(run(&["rules"], &[]).1, run(&["--list-rules"], &[]).1);
    let (code, out, _) = run(&["explain", "P003"], &[]);
    assert_eq!(code, 0);
    assert_eq!(out, run(&["--explain", "P003"], &[]).1);
    let (code, _, err) = run(&["explain", "Z999"], &[]);
    assert_eq!(code, 2);
    assert!(err.contains("unknown rule `Z999`"), "{err}");
}

#[test]
fn graph_formats() {
    let ws = workspace();
    let base = [p(ws.path()), "--no-ros"];
    let (code, text, _) = run(&[&["graph"][..], &base].concat(), &[]);
    assert_eq!(code, 0);
    assert!(
        text.contains("/talker") && text.contains("demo/talker"),
        "{text}"
    );
    assert_eq!(
        text,
        run(&[&base[..], &["--print-graph"]].concat(), &[]).1,
        "old flag prints the same"
    );

    let (_, json, _) = run(
        &[&["graph"][..], &base, &["--format", "json"]].concat(),
        &[],
    );
    let v: serde_json::Value = serde_json::from_str(&json).unwrap();
    let g = &v["graphs"][0];
    let topic = g["topics"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["name"] == "/chatter")
        .expect("/chatter");
    assert_eq!(topic["type"], "std_msgs::msg::String");
    assert_eq!(topic["publishers"].as_array().unwrap().len(), 1);
    assert_eq!(topic["subscribers"].as_array().unwrap().len(), 1);

    let (_, dot, _) = run(&[&["graph"][..], &base, &["--format", "dot"]].concat(), &[]);
    assert!(
        dot.starts_with("digraph rosfix {") && dot.trim_end().ends_with('}'),
        "{dot}"
    );
    assert!(
        dot.contains("shape=ellipse, label=\"/chatter\\nstd_msgs::msg::String\""),
        "{dot}"
    );
    // A quote in a node name is escaped, not left to break the DOT file.
    assert!(dot.contains("say \\\"hi\\\""), "{dot}");
    assert_eq!(dot.matches('{').count(), dot.matches('}').count());

    let (_, mm, _) = run(
        &[&["graph"][..], &base, &["--format", "mermaid"]].concat(),
        &[],
    );
    assert!(mm.starts_with("flowchart LR\n"));
    assert!(mm.contains("([\"/chatter\"])"), "{mm}");
    assert!(mm.contains("#quot;hi#quot;"), "{mm}");
    assert_eq!(
        mm.matches("subgraph").count(),
        mm.matches("\n  end\n").count()
    );

    let out = ws.path().join("g.dot");
    run(
        &[&["graph"][..], &base, &["--format", "dot", "-o", p(&out)]].concat(),
        &[],
    );
    assert_eq!(std::fs::read_to_string(out).unwrap(), dot);

    // The callback graph: the talker's timer with its period, the listener's subscription
    // and the edge from the talker's publisher to that callback.
    let (_, cb, _) = run(
        &[&["graph"][..], &base, &["--format", "callbacks"]].concat(),
        &[],
    );
    let v: serde_json::Value = serde_json::from_str(&cb).unwrap();
    assert_eq!(v["format"], "rosfix-callback-graph");
    let g = &v["graphs"][0];
    let node = |name: &str| {
        g["nodes"]
            .as_array()
            .unwrap()
            .iter()
            .find(|n| n["name"].as_str().unwrap().contains(name))
            .unwrap()
            .clone()
    };
    let talker = node("talker");
    let timer = &talker["callbacks"][0];
    assert_eq!(
        (timer["kind"].as_str(), timer["period_ms"].as_f64()),
        (Some("timer"), Some(250.0)),
        "{cb}"
    );
    assert_eq!(talker["publishers"][0]["topic"], "/chatter");
    let listener = node("hi");
    let sub = &listener["callbacks"][0];
    assert_eq!(
        (sub["kind"].as_str(), sub["topic"].as_str()),
        (Some("subscription"), Some("/chatter")),
        "{cb}"
    );
    let edge = &g["edges"][0];
    assert_eq!(
        (edge["from_node"].as_str(), edge["to_callback"].as_str()),
        (talker["id"].as_str(), sub["id"].as_str()),
        "{cb}"
    );
}

#[test]
fn baseline_command_hides_recorded_findings() {
    let ws = workspace();
    let file = tempfile::tempdir().unwrap();
    let b = file.path().join("b.json");
    let (code, _, err) = run(&["baseline", p(ws.path()), "--no-ros", "-o", p(&b)], &[]);
    assert_eq!(code, 0, "{err}");
    assert!(err.contains("fingerprint(s)"), "{err}");
    let (code, _, err) = run(
        &[
            "check",
            p(ws.path()),
            "--no-ros",
            "--baseline",
            p(&b),
            "--fail-on",
            "info",
        ],
        &[],
    );
    assert_eq!(code, 0, "{err}");
}

#[test]
fn init_writes_valid_files_and_keeps_existing_ones() {
    let dir = tempfile::tempdir().unwrap();
    let (code, out, err) = run(
        &["init", p(dir.path()), "--distro", "jazzy", "--pre-commit"],
        &[],
    );
    assert_eq!(code, 0, "{err}");
    assert!(out.contains("created   rosfix.toml"), "{out}");
    let toml = std::fs::read_to_string(dir.path().join("rosfix.toml")).unwrap();
    assert!(toml.contains("distro = \"jazzy\""));
    let wf = std::fs::read_to_string(dir.path().join(".github/workflows/rosfix.yml")).unwrap();
    assert!(
        wf.contains(&format!(
            "uses: SohamWalam11/RosFix@v{}",
            env!("CARGO_PKG_VERSION")
        )) && wf.contains("distro: jazzy")
    );
    assert!(dir.path().join(".pre-commit-config.yaml").exists());
    // The generated configuration is accepted by check.
    let (code, _, err) = run(&["check", p(dir.path()), "--no-ros"], &[]);
    assert_eq!(code, 0, "{err}");
    // A second run keeps everything.
    std::fs::write(dir.path().join("rosfix.toml"), "fail_on = \"error\"\n").unwrap();
    let (_, out, _) = run(&["init", p(dir.path())], &[]);
    assert!(out.contains("kept      rosfix.toml"), "{out}");
    assert_eq!(
        std::fs::read_to_string(dir.path().join("rosfix.toml")).unwrap(),
        "fail_on = \"error\"\n"
    );
}

#[test]
fn doctor_exit_code_follows_errors() {
    let (code, out, _) = run(&["doctor"], &[]);
    assert_eq!(code, 0, "only warnings without a ROS environment:\n{out}");
    assert!(
        out.contains("ROS_DISTRO") && out.contains("0 error(s)"),
        "{out}"
    );
    let (code, out, _) = run(
        &["doctor"],
        &[
            ("ROS_DISTRO", "jazzy"),
            ("RMW_IMPLEMENTATION", "rmw_cyclonedds_cp"),
        ],
    );
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("Did you mean `rmw_cyclonedds_cpp`?"), "{out}");
}

#[test]
fn migrate_needs_a_known_source_distribution() {
    let ws = workspace();
    let (code, _, err) = run(&["migrate", p(ws.path()), "--to", "jazzy"], &[]);
    assert_eq!(code, 2);
    assert!(err.contains("the current distribution is unknown"), "{err}");
    let (code, _, err) = run(
        &[
            "migrate",
            p(ws.path()),
            "--from",
            "kilted",
            "--to",
            "rolling",
        ],
        &[],
    );
    assert_eq!(code, 2);
    assert!(err.contains("same knowledge pack"), "{err}");
    // A workspace without upstream nodes has nothing new on another distribution.
    let (code, _, err) = run(
        &[
            "migrate",
            p(ws.path()),
            "--from",
            "humble",
            "--to",
            "jazzy",
            "--fail-on",
            "info",
        ],
        &[],
    );
    assert_eq!(code, 0, "{err}");
    assert!(err.contains("humble -> jazzy: 0 new finding(s)"), "{err}");
}

#[test]
fn migrate_reports_an_upstream_rename() {
    let dir = tempfile::tempdir().unwrap();
    let files: &[(&str, &str)] = &[
        (
            "bringup/package.xml",
            "<package format=\"3\"><name>bringup</name><exec_depend>nav2_behaviors</exec_depend></package>",
        ),
        (
            "bringup/launch/nav.launch.xml",
            "<launch><node pkg=\"nav2_behaviors\" exec=\"behavior_server\" name=\"behavior_server\"><param from=\"$(find-pkg-share bringup)/config/b.yaml\"/></node></launch>",
        ),
        (
            "bringup/config/b.yaml",
            "behavior_server:\n  ros__parameters:\n    costmap_topic: local_costmap/costmap_raw\n",
        ),
    ];
    for (rel, text) in files {
        let f = dir.path().join(rel);
        std::fs::create_dir_all(f.parent().unwrap()).unwrap();
        std::fs::write(f, text).unwrap();
    }
    let (code, out, err) = run(
        &[
            "migrate",
            p(dir.path()),
            "--from",
            "humble",
            "--to",
            "jazzy",
            "--format",
            "json",
        ],
        &[],
    );
    assert_eq!(code, 1, "{err}");
    let v: serde_json::Value = serde_json::from_str(&out).unwrap();
    let d = v["diagnostics"].as_array().unwrap();
    assert!(
        d.iter()
            .any(|x| x["message"].as_str().unwrap().contains("costmap_topic")),
        "{out}"
    );
    // Going the other way, the parameter exists again.
    let (code, _, err) = run(
        &[
            "migrate",
            p(dir.path()),
            "--from",
            "jazzy",
            "--to",
            "humble",
            "--fail-on",
            "warning",
        ],
        &[],
    );
    assert!(!err.contains("costmap_topic"), "{err}");
    let _ = code;
}

#[test]
fn triage_explains_a_launch_error_with_its_finding() {
    let dir = tempfile::tempdir().unwrap();
    let launch = "from launch import LaunchDescription\nfrom launch.actions import DeclareLaunchArgument\nfrom launch.substitutions import LaunchConfiguration\nfrom launch_ros.actions import Node\ndef generate_launch_description():\n    return LaunchDescription([\n        DeclareLaunchArgument('use_sim_time', default_value='false'),\n        Node(package='demo', executable='talker', parameters=[{'use_sim_time': LaunchConfiguration('use_sim_tme')}]),\n    ])\n";
    for (rel, text) in [
        (
            "demo/package.xml",
            "<package format=\"3\"><name>demo</name><exec_depend>launch_ros</exec_depend></package>",
        ),
        ("demo/launch/a.launch.py", launch),
    ] {
        let f = dir.path().join(rel);
        std::fs::create_dir_all(f.parent().unwrap()).unwrap();
        std::fs::write(f, text).unwrap();
    }
    let log = dir.path().join("launch.log");
    std::fs::write(
        &log,
        "[INFO] [launch]: All log files can be found below /tmp\n[ERROR] [launch]: Caught exception in launch (see debug for traceback): launch configuration 'use_sim_tme' does not exist\n",
    )
    .unwrap();
    let (code, out, err) = run(
        &[
            "triage",
            p(&log),
            p(dir.path()),
            "--no-ros",
            "--format",
            "json",
        ],
        &[],
    );
    assert_eq!(code, 0, "{err}");
    let v: serde_json::Value = serde_json::from_str(&out).unwrap_or_else(|e| panic!("{e}: {out}"));
    let items = v.as_array().unwrap();
    assert_eq!(items.len(), 1, "{out}");
    assert_eq!(items[0]["line"], 2);
    assert!(
        items[0]["findings"]
            .as_array()
            .unwrap()
            .iter()
            .any(|f| f["rule"] == "A001"),
        "{out}"
    );
    let (code, text, _) = run(&["triage", p(&log), p(dir.path()), "--no-ros"], &[]);
    assert_eq!(code, 0);
    assert!(text.contains("A001"), "{text}");
}

/// NoDL in: an installed package that registers a NoDL document for its executable gets its
/// parameters checked like a knowledge-pack entry. NoDL out: export writes valid documents.
#[test]
fn nodl_documents_in_and_out() {
    let prefix = tempfile::tempdir().unwrap();
    let pre = prefix.path();
    for (rel, text) in [
        ("share/ament_index/resource_index/packages/bat", ""),
        (
            "share/bat/package.xml",
            "<package format=\"3\"><name>bat</name></package>",
        ),
        ("lib/bat/monitor", "#!/bin/sh\n"),
        (
            "share/ament_index/resource_index/nodl/bat__monitor",
            "nodl_version: 2\nparameters:\n  publish_rate_hz:\n    type: double\n    default_value: 1.0\n  cell_count:\n    type: int\n    default_value: 4\npublishers:\n  - name: ~/state\n    type: sensor_msgs/msg/BatteryState\n    qos: {history: KEEP_LAST, depth: 5, reliability: RELIABLE}\n",
        ),
    ] {
        let f = pre.join(rel);
        std::fs::create_dir_all(f.parent().unwrap()).unwrap();
        std::fs::write(f, text).unwrap();
    }
    let ws = tempfile::tempdir().unwrap();
    for (rel, text) in [
        (
            "robot/package.xml",
            "<package format=\"3\"><name>robot</name><exec_depend>bat</exec_depend></package>",
        ),
        (
            "robot/config/bat.yaml",
            "monitor:\n  ros__parameters:\n    publish_rate_hz: 2\n    cell_cuont: 6\n",
        ),
        (
            "robot/launch/bat.launch.xml",
            "<launch><node pkg=\"bat\" exec=\"monitor\" name=\"monitor\"><param from=\"$(find-pkg-share robot)/config/bat.yaml\"/></node></launch>",
        ),
    ] {
        let f = ws.path().join(rel);
        std::fs::create_dir_all(f.parent().unwrap()).unwrap();
        std::fs::write(f, text).unwrap();
    }
    let (_, out, err) = run(
        &[
            "check",
            p(ws.path()),
            "--ros-prefix",
            p(pre),
            "--format",
            "json",
            "--fail-on",
            "never",
        ],
        &[],
    );
    let v: serde_json::Value = serde_json::from_str(&out).unwrap_or_else(|e| panic!("{e}: {err}"));
    let found: Vec<(String, String)> = v["diagnostics"]
        .as_array()
        .unwrap()
        .iter()
        .map(|d| {
            (
                d["rule"].as_str().unwrap().to_string(),
                d["message"].as_str().unwrap().to_string(),
            )
        })
        .collect();
    assert!(
        found
            .iter()
            .any(|(r, m)| r == "P004" && m.contains("publish_rate_hz")),
        "{found:#?}"
    );
    assert!(
        found
            .iter()
            .any(|(r, m)| r == "P003" && m.contains("cell_cuont")),
        "{found:#?}"
    );

    // Out: one document per linked executable, parameters with their literal defaults.
    let src = tempfile::tempdir().unwrap();
    for (rel, text) in [
        (
            "talk/package.xml",
            "<package format=\"3\"><name>talk</name></package>",
        ),
        (
            "talk/CMakeLists.txt",
            "project(talk)\nadd_executable(talker src/t.cpp)\ninstall(TARGETS talker DESTINATION lib/${PROJECT_NAME})\n",
        ),
        (
            "talk/src/t.cpp",
            "#include <rclcpp/rclcpp.hpp>\n#include <std_msgs/msg/string.hpp>\nclass T : public rclcpp::Node { public: T() : Node(\"talker\") {\n  declare_parameter(\"rate\", 2.5);\n  declare_parameter<std::string>(\"frame\", \"map\");\n  declare_parameter(\"gain\", compute_gain());\n  pub_ = create_publisher<std_msgs::msg::String>(\"chatter\", rclcpp::QoS(7).reliable());\n} rclcpp::Publisher<std_msgs::msg::String>::SharedPtr pub_; };\n",
        ),
    ] {
        let f = src.path().join(rel);
        std::fs::create_dir_all(f.parent().unwrap()).unwrap();
        std::fs::write(f, text).unwrap();
    }
    let (code, doc, err) = run(&["nodl", "export", p(src.path()), "--no-ros"], &[]);
    assert_eq!(code, 0, "{err}");
    for want in [
        "nodl_version: 2",
        "  rate:\n    type: double\n    default_value: 2.5\n",
        "  frame:\n    type: string\n    default_value: \"map\"\n",
        // `compute_gain()`: neither the type nor the value is known, so nothing is claimed.
        "# ? parameters: gain: type not known statically",
        "publishers:\n  - name: \"chatter\"\n    type: std_msgs/msg/String\n    qos: {history: KEEP_LAST, depth: 7, reliability: RELIABLE",
    ] {
        assert!(doc.contains(want), "missing {want:?} in:\n{doc}");
    }
}

#[test]
fn check_bag_compares_the_graph_with_a_recording() {
    let ws = workspace();
    // demo: talker publishes /chatter (std_msgs/String, reliable); the launch file starts it.
    let bag = tempfile::tempdir().unwrap();
    let meta = "rosbag2_bagfile_information:\n  version: 5\n  topics_with_message_count:\n    - topic_metadata:\n        name: /chatter\n        type: std_msgs/msg/Int32\n        serialization_format: cdr\n        offered_qos_profiles: \"- history: 3\\n  depth: 0\\n  reliability: 2\\n  durability: 2\\n\"\n      message_count: 10\n    - topic_metadata:\n        name: /camera/image\n        type: sensor_msgs/msg/Image\n        serialization_format: cdr\n        offered_qos_profiles: \"\"\n      message_count: 3\n";
    std::fs::write(bag.path().join("metadata.yaml"), meta).unwrap();
    let (code, out, err) = run(
        &[
            "check-bag",
            p(bag.path()),
            p(ws.path()),
            "--no-ros",
            "--format",
            "json",
        ],
        &[],
    );
    assert_eq!(code, 1, "a type mismatch fails: {err}");
    let v: serde_json::Value = serde_json::from_str(&out).unwrap_or_else(|e| panic!("{e}: {out}"));
    let kinds: Vec<(&str, &str)> = v["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| (i["kind"].as_str().unwrap(), i["topic"].as_str().unwrap()))
        .collect();
    assert!(kinds.contains(&("type_mismatch", "/chatter")), "{kinds:?}");
    assert!(kinds.contains(&("qos_differs", "/chatter")), "{kinds:?}");
    assert!(
        kinds.contains(&("no_static_publisher", "/camera/image")),
        "{kinds:?}"
    );

    // A matching recording passes; with --launch, a published topic that is missing is named.
    let ok = "/rosout [rcl_interfaces/msg/Log]\n";
    let list = bag.path().join("topics.txt");
    std::fs::write(&list, ok).unwrap();
    let (code, text, err) = run(
        &[
            "check-bag",
            p(&list),
            p(ws.path()),
            "--no-ros",
            "--launch",
            "demo.launch.xml",
        ],
        &[],
    );
    assert_eq!(code, 0, "{err}");
    assert!(text.contains("missing  /chatter"), "{text}");
    let (code, _, err) = run(
        &[
            "check-bag",
            p(&list),
            p(ws.path()),
            "--no-ros",
            "--launch",
            "nope.launch.py",
        ],
        &[],
    );
    assert_eq!(code, 2);
    assert!(err.contains("no launch graph"), "{err}");
}

#[test]
fn interactive_shell_runs_commands_until_exit() {
    use std::io::Write;
    let ws = workspace();
    let mut child = Command::new(env!("CARGO_BIN_EXE_rosfix"))
        .env("ROSFIX_NO_HISTORY", "1")
        .args(["shell", p(ws.path())])
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .env_remove("ROS_DISTRO")
        .env_remove("AMENT_PREFIX_PATH")
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(b"help\nexplain P003\nrosfix rules\ncheck --no-ros --no-color --fail-on never\ncd does-not-exist\nbogus-command\ncd demo\npwd\nhistory\nexit\nexplain P004\n")
        .unwrap();
    let out = child.wait_with_output().unwrap();
    let (stdout, stderr) = (
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr),
    );
    assert!(out.status.success(), "{stderr}");
    assert!(
        stdout.contains("shell, workspace") && stdout.contains("Shell commands:"),
        "{stdout}"
    );
    assert!(stdout.contains("P003 (params-undeclared)"), "{stdout}");
    assert!(stdout.contains("R001  core"), "rules ran: {stdout}");
    assert!(
        stdout.contains("P004"),
        "check ran on the workspace: {stdout}"
    );
    assert!(stderr.contains("cd does-not-exist"), "{stderr}");
    assert!(
        stderr.contains("unrecognized") || stderr.contains("error"),
        "a typo does not end the shell: {stderr}"
    );
    assert!(
        stdout.lines().any(|l| l.trim_end().ends_with("demo")),
        "cd changed the workspace: {stdout}"
    );
    assert!(stdout.contains("   9  history"), "{stdout}");
    // Nothing after `exit` runs.
    assert!(!stdout.contains("P004 (params-type-mismatch)"), "{stdout}");
}

#[test]
fn docs_topics() {
    let (code, out, _) = run(&["docs"], &[]);
    assert_eq!(code, 0);
    assert!(out.contains("rosfix manual") && out.contains("    rules "));
    let (_, rules, _) = run(&["docs", "rules"], &[]);
    let (_, list, _) = run(&["rules"], &[]);
    assert_eq!(
        rules.matches("\n## ").count(),
        list.lines().count(),
        "one section per rule"
    );
    let (code, _, err) = run(&["docs", "nope"], &[]);
    assert_eq!(code, 2);
    assert!(err.contains("unknown topic `nope`"), "{err}");
}

#[test]
fn dashboard_shows_the_recorded_history_and_the_current_scan() {
    let ws = workspace();
    let cache = tempfile::tempdir().unwrap();
    let env = [
        ("ROSFIX_CACHE_DIR", p(cache.path())),
        ("ROSFIX_NO_HISTORY", ""),
    ];
    run(&["check", p(ws.path()), "--no-ros", "--no-color"], &env);
    run(&["rules"], &env);
    let (code, _, err) = run(&["dashboard", p(ws.path()), "--no-ros", "--no-open"], &env);
    assert_eq!(code, 0, "{err}");

    // One line per command, the dashboard's own included.
    let history = std::fs::read_to_string(cache.path().join("history.jsonl")).unwrap();
    let entries: Vec<serde_json::Value> = history
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    let commands: Vec<&str> = entries
        .iter()
        .map(|e| e["command"].as_str().unwrap())
        .collect();
    assert_eq!(commands, ["check", "rules", "dashboard"]);
    assert!(entries[0]["scan"]["rules"].as_object().is_some());
    assert!(entries[1].get("scan").is_none());

    let page = std::fs::read_to_string(cache.path().join("dashboard.html")).unwrap();
    let start = page.find("id=\"rosfix-data\">").unwrap() + "id=\"rosfix-data\">".len();
    let end = start + page[start..].find("</script>").unwrap();
    let data: serde_json::Value = serde_json::from_str(&page[start..end]).unwrap();
    assert_eq!(
        data["v"], 2,
        "payload format 2: finding keys, status, code and fix diffs"
    );
    // The check and this dashboard are the workspace's two runs; `rules` scanned nothing.
    assert_eq!(data["history"]["runs"].as_array().unwrap().len(), 2);
    assert_eq!(data["history"]["runs_total"], 3);
    assert_eq!(
        data["scan"]["findings_total"].as_u64().unwrap() as usize,
        data["scan"]["findings"].as_array().unwrap().len()
    );

    // The template has no data and needs no workspace.
    let out = cache.path().join("template.html");
    let (code, _, err) = run(&["dashboard", "--template", "-o", p(&out)], &[]);
    assert_eq!(code, 0, "{err}");
    assert!(
        !std::fs::read_to_string(&out)
            .unwrap()
            .contains("id=\"rosfix-data\"")
    );
}

#[test]
fn no_history_is_written_when_turned_off() {
    let ws = workspace();
    let cache = tempfile::tempdir().unwrap();
    run(
        &["check", p(ws.path()), "--no-ros"],
        &[("ROSFIX_CACHE_DIR", p(cache.path()))],
    );
    assert!(!cache.path().join("history.jsonl").exists());
}
