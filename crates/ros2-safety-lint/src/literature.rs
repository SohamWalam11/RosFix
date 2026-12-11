//! Research basis of each rule family: papers on the class of problem a rule checks, shown by
//! `rosfix explain`. Offline. Every DOI was checked against OpenAlex (November 2026).

pub struct Paper {
    /// Authors, title, venue and year.
    pub cite: &'static str,
    pub doi: &'static str,
}

const CANELAS: Paper = Paper {
    cite: "Canelas, Schmerl, Fonseca, Timperley. Understanding Misconfigurations in ROS: An Empirical Study and Current Approaches. ISSTA 2024",
    doi: "10.1145/3650212.3680350",
};
const ROSDISCOVER: Paper = Paper {
    cite: "Timperley et al. ROSDiscover: Statically Detecting Run-Time Architecture Misconfigurations in Robotics Systems. ICSA 2022",
    doi: "10.1109/icsa53651.2022.00019",
};
const ROSPEC: Paper = Paper {
    cite: "ROSpec: A Domain-Specific Language for ROS-Based Robot Software. Proc. ACM Program. Lang. (PACMPL) 2025",
    doi: "10.1145/3763169",
};
const MALAVOLTA: Paper = Paper {
    cite: "Malavolta, Lewis, Schmerl, Lago, Garlan. How Do You Architect Your Robots? State of the Practice and Guidelines for ROS-Based Systems. ICSE-SEIP 2020",
    doi: "10.1145/3377813.3381358",
};
const CASINI: Paper = Paper {
    cite: "Casini, Blass, Luetkebohle, Brandenburg. Response-Time Analysis of ROS 2 Processing Chains Under Reservation-Based Scheduling. ECRTS 2019",
    doi: "10.4230/lipics.ecrts.2019.6",
};
const EXECUTOR_PRIORITY: Paper = Paper {
    cite: "Dynamic Priority Scheduling of Multithreaded ROS 2 Executor With Shared Resources. IEEE TCAD 2024",
    doi: "10.1109/tcad.2024.3445259",
};
const KRONAUER: Paper = Paper {
    cite: "Kronauer, Pohlmann, Matthe, Smejkal, Fettweis. Latency Analysis of ROS2 Multi-Node Systems. MFI 2021",
    doi: "10.1109/mfi52462.2021.9591166",
};
const ROS_CONTROL: Paper = Paper {
    cite: "Chitta et al. ros_control: A Generic and Simple Control Framework for ROS. JOSS 2017",
    doi: "10.21105/joss.00456",
};
const KOLAK: Paper = Paper {
    cite: "Kolak, Afzal, Le Goues, Hilton, Timperley. It Takes a Village to Build a Robot: An Empirical Study of the ROS Ecosystem. ICSME 2020",
    doi: "10.1109/icsme46990.2020.00048",
};
const ROBUST: Paper = Paper {
    cite: "Timperley et al. ROBUST: 221 Bugs in the Robot Operating System. Empirical Software Engineering 2024",
    doi: "10.1007/s10664-024-10440-0",
};
const IBUGS: Paper = Paper {
    cite: "Chen et al. An Empirical Study of Interaction Bugs in ROS-based Software. arXiv 2025",
    doi: "10.48550/arxiv.2507.10235",
};
const ROS2: Paper = Paper {
    cite: "Macenski, Foote, Gerkey, Lalancette, Woodall. Robot Operating System 2: Design, Architecture, and Uses in the Wild. Science Robotics 2022",
    doi: "10.1126/scirobotics.abm6074",
};
const QOS_CHAIN: Paper = Paper {
    cite: "Dependency Chain Analysis of ROS 2 DDS QoS Policies: From Lifecycle Tutorial to Static Validation. IEEE Internet of Things Journal 2026",
    doi: "10.1109/jiot.2026.3728458",
};
const ROS2_PERF: Paper = Paper {
    cite: "Maruyama, Kato, Azumi. Exploring the Performance of ROS2. EMSOFT 2016",
    doi: "10.1145/2968478.2968502",
};
const DDS_REVIEW: Paper = Paper {
    cite: "A Systematic Literature Review of DDS Middleware in Robotic Systems. Robotics 2025",
    doi: "10.3390/robotics14050063",
};
const NAV2: Paper = Paper {
    cite: "Macenski, Martin, White, Gines Clavero. The Marathon 2: A Navigation System. IROS 2020",
    doi: "10.1109/iros45743.2020.9341207",
};
const TF: Paper = Paper {
    cite: "Foote. tf: The Transform Library. TePRA 2013",
    doi: "10.1109/tepra.2013.6556373",
};
const SROS2: Paper = Paper {
    cite: "Mayoral-Vilches, White, Caiazza, Arguedas. SROS2: Usable Cyber Security Tools for ROS 2. IROS 2022",
    doi: "10.1109/iros47612.2022.9982129",
};
const ROS2_SECURITY: Paper = Paper {
    cite:
        "Kim et al. Security and Performance Considerations in ROS 2: A Balancing Act. arXiv 2018",
    doi: "10.48550/arxiv.1809.09566",
};
const MOVEIT: Paper = Paper {
    cite: "Coleman, Sucan, Chitta, Correll. Reducing the Barrier to Entry of Complex Robotic Software: a MoveIt! Case Study. arXiv 2014",
    doi: "10.48550/arxiv.1404.3785",
};
const URDF: Paper = Paper {
    cite: "Understanding URDF: A Dataset and Analysis. IEEE Robotics and Automation Letters 2024",
    doi: "10.1109/lra.2024.3381482",
};

const WEBASSEMBLY: Paper = Paper {
    cite: "Haas, Rossberg, Schuff, Titzer et al. Bringing the Web up to Speed with WebAssembly. PLDI 2017",
    doi: "10.1145/3062341.3062363",
};

const ROBOT_LOCALIZATION: Paper = Paper {
    cite: "Moore, Stouch. A Generalized Extended Kalman Filter Implementation for the Robot Operating System. Intelligent Autonomous Systems 13 (AISC), 2015",
    doi: "10.1007/978-3-319-08338-4_25",
};
const SLAM_TOOLBOX: Paper = Paper {
    cite: "Macenski, Jambrecic. SLAM Toolbox: SLAM for the Dynamic World. JOSS 2021",
    doi: "10.21105/joss.02783",
};

/// Papers on the class of problem `rule` checks (by rule family), most specific first.
pub fn for_rule(rule: &str) -> &'static [Paper] {
    match rule.as_bytes().first() {
        Some(b'P' | b'R') => &[CANELAS, ROSPEC],
        Some(b'T') => &[ROSDISCOVER, CANELAS, MALAVOLTA],
        Some(b'E') => &[CASINI, EXECUTOR_PRIORITY, KRONAUER],
        Some(b'C') => &[ROS_CONTROL],
        Some(b'L') => &[KOLAK, ROBUST],
        Some(b'S') => &[CANELAS, ROS2],
        Some(b'Q') => &[QOS_CHAIN, ROS2_PERF, ROS2],
        Some(b'N') => &[NAV2],
        Some(b'M') => &[ROS2, NAV2],
        Some(b'F') => &[TF],
        Some(b'A') => &[CANELAS, ROSDISCOVER],
        Some(b'D') => &[DDS_REVIEW, ROS2_PERF],
        Some(b'X') => &[SROS2, ROS2_SECURITY],
        Some(b'V') => &[MOVEIT],
        Some(b'U') => &[URDF],
        Some(b'O') => &[ROS2],
        Some(b'I') => &[IBUGS],
        Some(b'K') => &[ROBUST, IBUGS],
        Some(b'H') => &[ROBOT_LOCALIZATION, SLAM_TOOLBOX],
        Some(b'W') => &[WEBASSEMBLY],
        // Other families (and new ones): the empirical study of ROS misconfiguration.
        _ => &[CANELAS],
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn every_rule_has_papers() {
        for r in crate::rules::RULES {
            let papers = super::for_rule(r.id);
            assert!(!papers.is_empty(), "{}", r.id);
            for p in papers {
                assert!(
                    p.doi.starts_with("10.") && !p.doi.contains(' '),
                    "{}",
                    p.doi
                );
            }
        }
    }
}
