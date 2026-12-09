from setuptools import setup
setup(
    name='demo_py',
    packages=['demo_py'],
    data_files=[('share/demo_py/launch', ['launch/demo.launch.py']), ('share/demo_py/config', ['config/params.yaml'])],
    entry_points={'console_scripts': ['talker = demo_py.talker:main']},
)
