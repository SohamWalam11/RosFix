//! Message stamps taken from the wall clock instead of the node's clock.
//!
//! A node's own clock (`now()`, `get_clock()->now()`, `self.get_clock().now()`) follows
//! `use_sim_time`. A clock constructed on the spot (`rclcpp::Clock().now()`,
//! `rclpy.clock.Clock().now()`, even with ROS time) is attached to no time source and always
//! reads system time, as do `std::chrono::system_clock` and Python's `time.time()`.

use crate::source::{FileId, Loc};
use regex::Regex;
use std::sync::OnceLock;

/// `<lhs ending in a stamp field> = <rhs>` (C++ up to `;`, Python to the end of the line).
fn assign_re(python: bool) -> &'static Regex {
    static CPP: OnceLock<Regex> = OnceLock::new();
    static PY: OnceLock<Regex> = OnceLock::new();
    if python {
        PY.get_or_init(|| {
            Regex::new(r"(?m)^[ \t]*(?:[\w.\[\]]*\.)?stamp(?:\.sec)?[ \t]*=[ \t]*([^=\n#][^\n#]*)")
                .unwrap()
        })
    } else {
        CPP.get_or_init(|| {
            Regex::new(r"[\w.\[\]>-]*\bstamp(?:\.sec)?\s*=\s*([^;=][^;]*);").unwrap()
        })
    }
}

fn wall_re(python: bool) -> &'static Regex {
    static CPP: OnceLock<Regex> = OnceLock::new();
    static PY: OnceLock<Regex> = OnceLock::new();
    if python {
        PY.get_or_init(|| {
            Regex::new(r"(?:^|[^\w.])(?:rclpy\.clock\.)?Clock\([^)]*\)\.now\(\)|\btime\.time\(\)")
                .unwrap()
        })
    } else {
        CPP.get_or_init(|| {
            Regex::new(r"rclcpp::Clock\s*(?:\([^)]*\)|\{[^}]*\})\s*\.\s*now\s*\(|rclcpp::Clock::make_shared\s*\([^)]*\)\s*->\s*now\s*\(|system_clock::now\s*\(")
                .unwrap()
        })
    }
}

/// Assignments of a wall-clock time to a message stamp.
pub fn wall_clock_stamps(file: FileId, src: &str, python: bool) -> Vec<Loc> {
    assign_re(python)
        .captures_iter(src)
        .filter_map(|c| {
            let rhs = c.get(1)?;
            let m = c.get(0).unwrap();
            let line_start = src[..m.start()].rfind('\n').map_or(0, |i| i + 1);
            if src[line_start..m.start()].contains("//") {
                return None;
            }
            wall_re(python).is_match(rhs.as_str()).then(|| {
                let start = m.start() + (m.as_str().len() - m.as_str().trim_start().len());
                Loc::new(file, start, m.end())
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::wall_clock_stamps;

    fn hits(src: &str, py: bool) -> usize {
        wall_clock_stamps(0, src, py).len()
    }

    #[test]
    fn cpp() {
        assert_eq!(hits("msg.header.stamp = rclcpp::Clock().now();", false), 1);
        assert_eq!(
            hits("t.header.stamp = rclcpp::Clock(RCL_ROS_TIME).now();", false),
            1
        );
        assert_eq!(
            hits(
                "m->header.stamp = rclcpp::Time(std::chrono::system_clock::now().time_since_epoch().count());",
                false
            ),
            1
        );
        assert_eq!(hits("msg.header.stamp = now();", false), 0);
        assert_eq!(
            hits("msg.header.stamp = this->get_clock()->now();", false),
            0
        );
        assert_eq!(
            hits("if (msg.header.stamp == rclcpp::Clock().now()) {}", false),
            0
        );
        assert_eq!(
            hits("  // msg.header.stamp = rclcpp::Clock().now();", false),
            0
        );
    }

    #[test]
    fn python() {
        assert_eq!(
            hits("    msg.header.stamp = Clock().now().to_msg()\n", true),
            1
        );
        assert_eq!(hits("    t.header.stamp.sec = int(time.time())\n", true), 1);
        assert_eq!(
            hits(
                "    msg.header.stamp = self.get_clock().now().to_msg()\n",
                true
            ),
            0
        );
        assert_eq!(hits("    self.last_stamp = time.time()\n", true), 0);
        assert_eq!(
            hits(
                "    msg.header.stamp = node.get_clock().now().to_msg()  # Clock().now()\n",
                true
            ),
            0
        );
    }
}
