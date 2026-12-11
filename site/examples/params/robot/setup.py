from setuptools import setup
setup(
    name='robot',
    packages=['robot'],
    data_files=[('share/robot/launch', ['launch/robot.launch.xml']), ('share/robot/config', ['config/driver.yaml', 'config/planner.yaml'])],
    entry_points={'console_scripts': ['driver = robot.driver:main', 'planner = robot.planner:main']},
)
