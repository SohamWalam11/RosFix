from setuptools import find_packages, setup

package_name = 'ament_rosfix'

setup(
    name=package_name,
    version='0.2.10',
    packages=find_packages(exclude=['test']),
    data_files=[
        ('share/' + package_name, ['package.xml']),
        ('share/ament_index/resource_index/packages', ['resource/' + package_name]),
    ],
    install_requires=['setuptools'],
    zip_safe=True,
    author='Soham Kishor Walam',
    author_email='soham.walam2005@gmail.com',
    maintainer='Soham Kishor Walam',
    maintainer_email='soham.walam2005@gmail.com',
    url='https://github.com/SohamWalam11/RosFix',
    keywords=['ROS'],
    classifiers=[
        'Intended Audience :: Developers',
        'License :: OSI Approved :: Apache Software License',
        'License :: OSI Approved :: MIT License',
        'Programming Language :: Python',
        'Topic :: Software Development',
    ],
    description='Check ROS 2 packages with rosfix as an ament linter.',
    long_description=(
        'The ability to check ROS 2 packages with rosfix (cross-file static analysis of '
        'launch, parameter, C++/Python, manifest and robot description files) and '
        'generate xUnit test result files.'
    ),
    license='MIT OR Apache-2.0',
    tests_require=['pytest'],
    entry_points={
        'console_scripts': [
            'ament_rosfix = ament_rosfix.main:main',
        ],
    },
)
