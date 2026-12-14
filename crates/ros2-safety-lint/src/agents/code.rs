//! Helpers for agents that read node source: constructors, callback bodies and the
//! function enclosing a position. All ranges are byte offsets into the file text.

use crate::facts::{CallbackTarget, CodeFacts, FunctionInfo, Lang, NodeImpl};

/// The innermost function whose body contains `pos`.
pub fn enclosing(facts: &CodeFacts, pos: usize) -> Option<&FunctionInfo> {
    facts
        .functions
        .iter()
        .filter(|f| f.start <= pos && pos < f.end)
        .min_by_key(|f| f.end - f.start)
}

/// A node class's constructor (C++ `C::C` / `C() { … }`, Python `__init__`).
pub fn is_ctor(f: &FunctionInfo, lang: Lang) -> bool {
    match (lang, f.class.as_deref()) {
        (Lang::Python, Some(_)) => f.name == "__init__",
        (Lang::Cpp, Some(c)) => f.name == c,
        _ => false,
    }
}

/// Body ranges of a node's callbacks in this file: lambdas, and the methods they name.
pub fn callback_ranges(facts: &CodeFacts, imp: &NodeImpl) -> Vec<(usize, usize)> {
    let mut v = Vec::new();
    for cb in &imp.callbacks {
        match &cb.target {
            CallbackTarget::Inline { start, end } => v.push((*start, *end)),
            CallbackTarget::Function(name) => v.extend(
                facts
                    .functions
                    .iter()
                    .filter(|f| {
                        &f.name == name && (imp.class_name.is_none() || f.class == imp.class_name)
                    })
                    // A constructor is never a callback (a name resolved too eagerly).
                    .filter(|f| f.class.as_deref() != Some(f.name.as_str()))
                    .map(|f| (f.start, f.end)),
            ),
        }
    }
    v
}

/// Callback bodies that run repeatedly: one-shot timers that cancel themselves (deferred
/// initialisation) run once, like a constructor.
pub fn repeating_callback_ranges(
    text: &str,
    facts: &CodeFacts,
    imp: &NodeImpl,
) -> Vec<(usize, usize)> {
    callback_ranges(facts, imp)
        .into_iter()
        .filter(|r| !slice(text, *r).contains("cancel()"))
        .collect()
}

/// Text of `range` within `text` (empty when out of bounds).
pub fn slice(text: &str, (s, e): (usize, usize)) -> &str {
    text.get(s..e.min(text.len())).unwrap_or("")
}

#[cfg(test)]
mod tests {
    use crate::testutil::analyze_files;

    /// One package planting M003, F007, F008, P009, P010 and S005, plus their negatives.
    #[test]
    fn code_rules() {
        let lc = r#"#include <rclcpp_lifecycle/lifecycle_node.hpp>
class Lc : public rclcpp_lifecycle::LifecycleNode {
public:
  Lc() : LifecycleNode("lc") {
    pub_ = create_publisher<std_msgs::msg::String>("out", 10);
  }
  CallbackReturn on_activate(const rclcpp_lifecycle::State &) override {
    return CallbackReturn::SUCCESS;
  }
  rclcpp_lifecycle::LifecyclePublisher<std_msgs::msg::String>::SharedPtr pub_;
};
"#;
        let cpp = r#"#include <rclcpp/rclcpp.hpp>
class Nav : public rclcpp::Node {
public:
  Nav() : Node("nav") {
    declare_parameter("rate", 10.0);
    start_ = now();
    tf_buffer_ = std::make_unique<tf2_ros::Buffer>(get_clock());
    auto listener = std::make_shared<tf2_ros::TransformListener>(*tf_buffer_);
    double r = get_parameter("rate").as_double();
    double g = get_parameter("gain").as_double();
    timer_ = create_wall_timer(std::chrono::seconds(1), [this]() {
      declare_parameter("late", 1);
      auto t = tf_buffer_->lookupTransform("map", "base_link", this->now());
      auto ok = tf_buffer_->lookupTransform("map", "base_link", tf2::TimePointZero);
    });
  }
  std::unique_ptr<tf2_ros::Buffer> tf_buffer_;
  rclcpp::TimerBase::SharedPtr timer_;
  rclcpp::Time start_;
};
int main(int argc, char ** argv) { rclcpp::init(argc, argv); rclcpp::spin(std::make_shared<Nav>()); }
"#;
        let launch = "from launch import LaunchDescription\nfrom launch_ros.actions import Node\ndef generate_launch_description():\n    return LaunchDescription([\n        Node(package='p', executable='nav', parameters=[{'use_sim_time': True}]),\n    ])\n";
        let d = analyze_files(&[
            (
                "p/package.xml",
                "<package format=\"3\"><name>p</name><depend>rclcpp</depend><export><build_type>ament_cmake</build_type></export></package>",
            ),
            (
                "p/CMakeLists.txt",
                "project(p)\nfind_package(rclcpp REQUIRED)\nadd_executable(nav src/n.cpp)\ninstall(TARGETS nav DESTINATION lib/${PROJECT_NAME})\ninstall(DIRECTORY launch DESTINATION share/${PROJECT_NAME})\n",
            ),
            ("p/src/n.cpp", cpp),
            ("p/src/lc.cpp", lc),
            ("p/launch/a.launch.py", launch),
        ]);
        let count = |r: &str| d.iter().filter(|x| x.rule == r).count();
        for (r, n) in [
            ("M003", 1),
            ("F007", 1),
            ("F008", 1),
            ("P009", 1),
            ("P010", 1),
            ("S005", 1),
        ] {
            assert_eq!(count(r), n, "{r}: {d:#?}");
        }
        assert!(
            d.iter()
                .any(|x| x.rule == "P009" && x.message.contains("`gain`"))
        );
    }
}
