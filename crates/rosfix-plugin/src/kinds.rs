//! The string-valued fields of the protocol, as enums.
//!
//! Each enum has an `Unknown` variant holding the raw string, so a plugin built with
//! this SDK keeps working when a newer rosfix sends a value it does not know yet.

use serde::{Deserialize, Deserializer, Serialize, Serializer};

macro_rules! string_enum {
    (
        $(#[$meta:meta])*
        $name:ident {
            $( $(#[$vmeta:meta])* $variant:ident => $text:literal ),+ $(,)?
        }
    ) => {
        $(#[$meta])*
        #[derive(Debug, Clone, PartialEq, Eq, Hash)]
        #[non_exhaustive]
        pub enum $name {
            $( $(#[$vmeta])* $variant, )+
            /// A value this version of the SDK does not know, as rosfix sent it.
            Unknown(String),
        }

        impl $name {
            /// The protocol string, such as it appears in rosfix.toml and the input JSON.
            pub fn as_str(&self) -> &str {
                match self {
                    $( Self::$variant => $text, )+
                    Self::Unknown(s) => s,
                }
            }

            /// Parses a protocol string; anything unrecognised becomes `Unknown`.
            pub fn parse(s: &str) -> Self {
                match s {
                    $( $text => Self::$variant, )+
                    other => Self::Unknown(other.to_owned()),
                }
            }
        }

        impl std::fmt::Display for $name {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str(self.as_str())
            }
        }

        impl<'de> Deserialize<'de> for $name {
            fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
                Ok(Self::parse(&String::deserialize(d)?))
            }
        }

        impl Serialize for $name {
            fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
                s.serialize_str(self.as_str())
            }
        }
    };
}

string_enum! {
    /// What a workspace file is, as rosfix classified it.
    FileKind {
        /// `package.xml`.
        Manifest => "manifest",
        /// `CMakeLists.txt`.
        CMakeLists => "cmakelists",
        /// `setup.py`.
        SetupPy => "setup_py",
        /// `setup.cfg`.
        SetupCfg => "setup_cfg",
        /// A Python launch file.
        LaunchPy => "launch_py",
        /// An XML launch file.
        LaunchXml => "launch_xml",
        /// A YAML launch file.
        LaunchYaml => "launch_yaml",
        /// A ROS parameter file.
        ParamYaml => "param_yaml",
        /// An RViz configuration.
        Rviz => "rviz",
        /// A URDF or xacro file.
        Urdf => "urdf",
        /// C++ source or header.
        Cpp => "cpp",
        /// Python source.
        Python => "python",
        /// SROS2 security files.
        Security => "security",
        /// A BehaviorTree XML file.
        BtXml => "bt_xml",
        /// MoveIt configuration.
        MoveIt => "moveit",
        /// A Gazebo bridge configuration.
        GzBridge => "gzbridge",
        /// ROS 1 leftovers.
        Ros1 => "ros1",
        /// `.msg`, `.srv` or `.action` definitions.
        Interface => "interface",
        /// Any other file rosfix indexed.
        Other => "other",
    }
}

string_enum! {
    /// How a launch file starts a node.
    NodeKind {
        /// `Node` / `<node>`.
        Node => "node",
        /// `LifecycleNode`.
        LifecycleNode => "lifecycle_node",
        /// A component loaded into a container.
        Composable => "composable",
        /// A component container.
        Container => "container",
    }
}

string_enum! {
    /// Whether rosfix found the node's source code.
    Implementation {
        /// The executable's source is in the workspace, so `endpoints` come from it.
        Resolved => "resolved",
        /// The package is installed, not in the workspace.
        External => "external",
        /// The package is in the workspace but the executable is not linked to a source.
        Unresolved => "unresolved",
    }
}

string_enum! {
    /// The role of an endpoint.
    EndpointKind {
        /// Publishes to a topic.
        Publisher => "publisher",
        /// Subscribes to a topic.
        Subscription => "subscription",
        /// Serves a service.
        ServiceServer => "service_server",
        /// Calls a service.
        ServiceClient => "service_client",
        /// Serves an action.
        ActionServer => "action_server",
        /// Calls an action.
        ActionClient => "action_client",
    }
}

impl EndpointKind {
    /// Publisher or subscription (a topic endpoint).
    pub fn is_topic(&self) -> bool {
        matches!(self, Self::Publisher | Self::Subscription)
    }
}

string_enum! {
    /// QoS reliability.
    Reliability {
        /// Reliable delivery.
        Reliable => "reliable",
        /// Best effort.
        BestEffort => "best_effort",
    }
}

string_enum! {
    /// QoS durability.
    Durability {
        /// No samples kept for late joiners.
        Volatile => "volatile",
        /// Late joiners receive the last samples.
        TransientLocal => "transient_local",
    }
}

string_enum! {
    /// How a package is built (`<build_type>` in package.xml).
    BuildType {
        /// `ament_cmake`.
        AmentCmake => "ament_cmake",
        /// `ament_python`.
        AmentPython => "ament_python",
        /// Plain `cmake`.
        Cmake => "cmake",
        /// Not stated or not recognised by rosfix.
        Other => "unknown",
    }
}

string_enum! {
    /// The tag a dependency is declared with in package.xml.
    DepKind {
        /// `<depend>`.
        Depend => "depend",
        /// `<build_depend>`.
        Build => "build",
        /// `<build_export_depend>`.
        BuildExport => "build_export",
        /// `<exec_depend>`.
        Exec => "exec",
        /// `<test_depend>`.
        Test => "test",
        /// `<buildtool_depend>`.
        BuildTool => "buildtool",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_and_unknown_values_round_trip() {
        let k: FileKind = serde_json::from_str(r#""launch_py""#).unwrap();
        assert_eq!(k, FileKind::LaunchPy);
        let new: FileKind = serde_json::from_str(r#""sdf""#).unwrap();
        assert_eq!(new, FileKind::Unknown("sdf".into()));
        assert_eq!(serde_json::to_string(&new).unwrap(), r#""sdf""#);
        assert_eq!(
            EndpointKind::parse("service_client"),
            EndpointKind::ServiceClient
        );
        assert!(!EndpointKind::ServiceClient.is_topic());
        assert_eq!(Reliability::BestEffort.to_string(), "best_effort");
    }
}
