#!/usr/bin/env bash
# Rebuilds the embedded knowledge packs from upstream source at each distro's branch.
# Run rarely (once per ROS distro cycle); the result is committed under
# crates/ros2-safety-lint/packs/. Requires git and a release build of rosfix-pack.
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
WORK="${WORK:-$ROOT/.packs-src}"
PACK_BIN="${PACK_BIN:-$ROOT/target/release/rosfix-pack}"
mkdir -p "$WORK"

# repo  humble-branch  jazzy-branch  kilted-branch   ("-" = not available)
REPOS=(
  "ros-navigation/navigation2      humble        jazzy         kilted"
  "ros-controls/ros2_controllers   humble        jazzy         kilted"
  "ros-controls/ros2_control       humble        jazzy         kilted"
  "ros/robot_state_publisher       humble        jazzy         kilted"
  "ros/joint_state_publisher       ros2          ros2          ros2"
  "ros2/geometry2                  humble        jazzy         kilted"
  "ros2/demos                      humble        jazzy         kilted"
  "SteveMacenski/slam_toolbox      humble        jazzy         kilted"
  "cra-ros-pkg/robot_localization  humble-devel  jazzy-devel   kilted-devel"
  # Added for 0.3.2: the ROS 2 packages launched or configured most often by the 1,960
  # GitHub repositories outside rosdistro (research/data/s10_launch_packages.txt), at the
  # branches each repository keeps per distribution (checked with git ls-remote).
  "ros2/rviz                       humble        jazzy         kilted"
  "ros2/rclcpp                     humble        jazzy         kilted"
  "gazebosim/ros_gz                humble        jazzy         kilted"
  "ros-simulation/gazebo_ros_pkgs  ros2          -             -"
  "ros-controls/gz_ros2_control    humble        jazzy         kilted"
  "ros-controls/control_toolbox    humble        jazzy         kilted"
  "ros-perception/image_pipeline   humble        jazzy         kilted"
  "ros-perception/image_common     humble        jazzy         kilted"
  "ros-perception/pointcloud_to_laserscan humble jazzy        kilted"
  "ros-perception/perception_pcl   humble        jazzy         kilted"
  "ros-perception/laser_filters    ros2          ros2          kilted"
  "moveit/moveit2                  humble        jazzy         kilted"
  "introlab/rtabmap_ros            humble-devel  jazzy-devel   kilted-devel"
  "ros2/cartographer_ros           ros2          ros2          ros2"
  "ros-tooling/topic_tools         humble        jazzy         kilted"
  "ros-drivers/joystick_drivers    ros2          ros2          ros2"
  "ros2/teleop_twist_keyboard      humble        jazzy         kilted"
  "ros-teleop/twist_mux            humble        rolling       rolling"
  "IntelRealSense/realsense-ros    ros2-master   ros2-master   ros2-master"
  "UniversalRobots/Universal_Robots_ROS2_Driver humble jazzy  kilted"
  "mavlink/mavros                  ros2          ros2          ros2"
  "ros/diagnostics                 ros2          ros2          ros2"
  "CCNYRoboticsLab/imu_tools       humble        jazzy         kilted"
  "ros-drivers/usb_cam             main          main          main"
  "ros-drivers/velodyne            ros2          jazzy-devel   rolling-devel"
  "ros-drivers/ros2_ouster_drivers humble        ros2          ros2"
  "ros/ros_tutorials               humble        jazzy         kilted"
  "ros-navigation/nav2_minimal_turtlebot_simulation - jazzy   kilted"
)

for idx in 1 2 3; do
  distro=$(echo "humble jazzy kilted" | cut -d' ' -f$idx)
  dirs=()
  for line in "${REPOS[@]}"; do
    read -r repo b1 b2 b3 <<<"$line"
    branch=$(echo "$b1 $b2 $b3" | cut -d' ' -f$idx)
    [ "$branch" = "-" ] && continue
    dest="$WORK/$distro/$(basename "$repo")"
    if [ ! -d "$dest" ]; then
      git clone --quiet --depth 1 --branch "$branch" "https://github.com/$repo.git" "$dest" \
        || { echo "skip $repo@$branch"; continue; }
    fi
    dirs+=("$dest")
  done
  "$PACK_BIN" --distro "$distro" --out "$ROOT/crates/ros2-safety-lint/packs/$distro.json.gz" "${dirs[@]}"
done
