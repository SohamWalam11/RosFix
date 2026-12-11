import rclpy
from rclpy.node import Node

class Planner(Node):
    def __init__(self):
        super().__init__('planner')
        self.declare_parameter('horizon', 2.0)
        self.declare_parameter('frame_id', 'map')

def main():
    rclpy.init()
    rclpy.spin(Planner())
