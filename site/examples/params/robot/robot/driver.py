import rclpy
from rclpy.node import Node

class Driver(Node):
    def __init__(self):
        super().__init__('driver')
        self.declare_parameter('max_speed', 1.5)
        self.declare_parameter('wheel_radius', 0.05)

def main():
    rclpy.init()
    rclpy.spin(Driver())
