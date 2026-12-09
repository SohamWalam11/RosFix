import os
from ament_index_python.packages import get_package_share_directory
from launch import LaunchDescription
from launch_ros.actions import Node

def generate_launch_description():
    cfg = os.path.join(get_package_share_directory('demo_py'), 'config', 'params.yaml')
    return LaunchDescription([Node(package='demo_py', executable='talker', parameters=[cfg])])
