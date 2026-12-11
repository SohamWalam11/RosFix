"""The string-valued fields of the protocol, as constants.

Input fields such as ``File.kind`` or ``Node.kind`` hold the plain string rosfix sent,
so a plugin keeps working when a newer rosfix sends a value this SDK does not know.
The classes below are ``str`` enums: each member compares equal to its protocol string,
so ``file.kind == FileKind.LAUNCH_PY`` and ``file.kind == "launch_py"`` mean the same.
"""

from __future__ import annotations

from enum import Enum


class _StrEnum(str, Enum):
    """A ``str`` enum whose members print as their protocol string."""

    def __str__(self) -> str:
        return str(self.value)

    @classmethod
    def known(cls, value: str) -> bool:
        """True when ``value`` is one of the strings this SDK knows."""
        return value in cls._value2member_map_


class FileKind(_StrEnum):
    """What a workspace file is, as rosfix classified it."""

    MANIFEST = "manifest"
    CMAKELISTS = "cmakelists"
    SETUP_PY = "setup_py"
    SETUP_CFG = "setup_cfg"
    LAUNCH_PY = "launch_py"
    LAUNCH_XML = "launch_xml"
    LAUNCH_YAML = "launch_yaml"
    PARAM_YAML = "param_yaml"
    RVIZ = "rviz"
    URDF = "urdf"
    CPP = "cpp"
    PYTHON = "python"
    SECURITY = "security"
    BT_XML = "bt_xml"
    MOVEIT = "moveit"
    GZBRIDGE = "gzbridge"
    ROS1 = "ros1"
    INTERFACE = "interface"
    OTHER = "other"


class NodeKind(_StrEnum):
    """How a launch file starts a node."""

    NODE = "node"
    LIFECYCLE_NODE = "lifecycle_node"
    COMPOSABLE = "composable"
    CONTAINER = "container"


class Implementation(_StrEnum):
    """Whether rosfix found the node's source code."""

    RESOLVED = "resolved"
    EXTERNAL = "external"
    UNRESOLVED = "unresolved"


class EndpointKind(_StrEnum):
    """The role of an endpoint."""

    PUBLISHER = "publisher"
    SUBSCRIPTION = "subscription"
    SERVICE_SERVER = "service_server"
    SERVICE_CLIENT = "service_client"
    ACTION_SERVER = "action_server"
    ACTION_CLIENT = "action_client"


class Reliability(_StrEnum):
    """QoS reliability."""

    RELIABLE = "reliable"
    BEST_EFFORT = "best_effort"


class Durability(_StrEnum):
    """QoS durability."""

    VOLATILE = "volatile"
    TRANSIENT_LOCAL = "transient_local"


class BuildType(_StrEnum):
    """A package's build type from package.xml."""

    AMENT_CMAKE = "ament_cmake"
    AMENT_PYTHON = "ament_python"
    CMAKE = "cmake"
    UNKNOWN = "unknown"


class DependKind(_StrEnum):
    """The package.xml tag a dependency comes from (``<depend>``, ``<build_depend>``, ...)."""

    DEPEND = "depend"
    BUILD = "build"
    BUILD_EXPORT = "build_export"
    EXEC = "exec"
    TEST = "test"
    BUILDTOOL = "buildtool"


class Severity(_StrEnum):
    """How serious a finding is. ``WARNING`` is the default."""

    INFO = "info"
    WARNING = "warning"
    ERROR = "error"
