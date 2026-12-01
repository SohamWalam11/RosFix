import rclpy
from rclpy.node import Node

class Talker(Node):
    def __init__(self):
        super().__init__('talker')
        self.declare_parameter('max_velocity', 1.0)
        self.declare_parameter('rate', 10)

def main():
    rclpy.init()
    rclpy.spin(Talker())
