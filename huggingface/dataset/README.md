---
license:
  - apache-2.0
  - mit
  - bsd-3-clause
  - bsd-2-clause
  - lgpl-2.1
  - lgpl-3.0
  - gpl-2.0
  - gpl-3.0
  - agpl-3.0
  - mpl-2.0
language:
  - en
pretty_name: rosfix knowledge packs
tags:
  - ros2
  - robotics
  - static-analysis
  - configuration
  - nav2
  - ros2-control
  - program-repair
size_categories:
  - 10K<n<100K
configs:
  - config_name: real_cases
    data_files: research/cases/real_cases.jsonl
  - config_name: real_cases_copyleft
    data_files: research/cases/real_cases_copyleft.jsonl
  - config_name: synthetic_cases
    data_files: research/cases/synthetic_cases.jsonl
  - config_name: merged_cases
    data_files: research/cases/merged_cases.jsonl
---

# rosfix knowledge packs

What popular ROS 2 packages declare, per ROS distribution, extracted from their source by
[rosfix](https://github.com/SohamWalam11/RosFix). rosfix embeds these files to check
configurations of packages you install from binaries (no source on your machine). Licensed under
Apache-2.0 or MIT, at your option. The data describes the listed upstream projects, which keep
their own licenses.

Since version `v0.2.9` this repository also holds the research data behind rosfix's repair
assistant (see [Research data](#research-data)). Each release is a git tag: load a fixed
snapshot with `revision="v0.2.9"`.

## Files

| File | Content |
|---|---|
| `packs/{humble,jazzy,kilted}.json.gz` | Per package: executables and rclcpp components, each node's declared parameters (name, type, default present), topics/services/actions with QoS; plus all pluginlib plugin class names and BehaviorTree.CPP node IDs registered by the packages |
| `keys/{humble,jazzy,kilted}.txt.gz` | Names `rosdep install` can resolve: packages released in the distribution (rosdistro) and rosdep system keys |
| `scripts/` | The scripts that rebuild both (`build_packs.sh`, `build_rosdep_keys.py`) |
| `research/` | Repair cases, ranker baselines, tokenizer and corpus lists (below) |

Sources (each built from the distribution's own branch): ros-navigation/navigation2,
ros-controls/ros2_controllers, ros-controls/ros2_control, ros/robot_state_publisher,
ros/joint_state_publisher, ros2/geometry2, ros2/demos, SteveMacenski/slam_toolbox,
cra-ros-pkg/robot_localization. Each pack records the exact commit of every source in its
`sources` field. Test sources are excluded.

## Contents (rebuilt 24 November 2026)

The packs are unchanged from `v0.2.3` to `v0.2.9`.

| Distribution | Packages | Executables | Components | Parameter declarations | Topic endpoints | System-default QoS | pluginlib classes | BT node IDs | rosdep keys |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| Humble | 42 | 100 | 54 | 2,335 | 290 | 4 | 242 | 54 | 4,590 |
| Jazzy | 44 | 96 | 38 | 3,051 | 240 | 6 | 281 | 65 | 4,696 |
| Kilted | 47 | 97 | 40 | 2,985 | 232 | 8 | 276 | 70 | 3,990 |

An endpoint created with `rclcpp::SystemDefaultsQoS()` or `rmw_qos_profile_system_default` has
`"system_default": true` and no reliability or durability. Its QoS is chosen by the middleware
(or a DDS profile file), so it is unknown, not the ROS default profile.

Changes in this rebuild: packs built before 24 November 2026 stored system-default endpoints
without the flag, and missed every parameter of Nav2's AMCL (declared through
`nav2_util::LifecycleNode::add_parameter`). AMCL now has 45 (Humble), 53 (Jazzy) and 54 (Kilted)
declared parameters.

A parameter name is `{"Exact": "name"}`, or `{"Suffix": "name"}` for a parameter declared under a
prefix only known at runtime (for example a plugin's own name).

## Uses

- Checking parameter names and types against what a node really declares (rosfix rules P003,
  P004, P007).
- Detecting renames between ROS releases: parameters (P007), plugin classes (N008),
  behavior-tree nodes (N009). One example: Nav2's `progress_checker_plugin` (Humble) became
  `progress_checker_plugins` (Jazzy).
- Validating `package.xml` dependencies against rosdep (L009).

## Loading

```python
import gzip, json
pack = json.load(gzip.open("packs/jazzy.json.gz"))
params = pack["packages"]["nav2_controller"]["executables"]["controller_server"]["params"]
print([next(iter(p["name"].values())) for p in params][:10])
keys = gzip.open("keys/jazzy.txt.gz").read().decode().split()
```

The format is versioned (`"format": 1`); fields added later are optional.

## Research data

Cases for ranking the repair of a misspelled name: a parameter key that a node does not declare
(rule P003) or a launched executable that does not exist (rule L001). Each case gives the wrong
name, the candidate names valid at that site, and the index of the correct one.

| File | Rows | Content |
|---|---:|---|
| `research/cases/real_cases.jsonl` | 8,149 | Cases from the real files of 119 ROS 2 repositories, permissive licences |
| `research/cases/real_cases_copyleft.jsonl` | 2,174 | Cases from the real files of 8 repositories under copyleft licences (LGPL, GPL, AGPL, MPL) |
| `research/cases/synthetic_cases.jsonl` | 16,456 | Cases built from declared parameter names alone |
| `research/cases/merged_cases.jsonl` | 24,605 | The synthetic cases followed by the real ones, in the same order |
| `research/baselines/builtin_scores.jsonl` | 123,025 | Built-in ranker scores, one row per fold and merged case |
| `research/baselines/decisions.jsonl` | 8,878 | Choices of the built-in ranker and of lexical ranking |
| `research/tokenizer/merges_8192.txt` | 7,935 merges | Byte-level BPE merges (token-id pairs) of the rosfix encoders' 8,192-token vocabulary |
| `research/corpus/corpus_*.json` | 7 lists | The repositories studied |
| `research/SOURCES.tsv` | 135 | Each source repository, its licence, and its cases in each file or held back |

**How the real cases were made.** In the real files of 1,052 rosdistro repositories (Jazzy,
Humble, Iron, Kilted and Rolling), each parameter key that a launch graph binds to a node with
closed declarations (P003), and each launched executable (L001), was corrupted with one of eight
operators (`op`: typo, double typo, abbreviation, abbreviation plus typo, dropped word, swapped
words, camelCase, plural). rosfix re-analysed the workspace, and the finding at the corrupted
span gives the case: the rule, the three surrounding lines (`context`) and the candidates
(`options`). Cases whose context contains the answer are dropped. Each site also adds one case
whose answer is removed from the candidates (`op`: `absent: siblings only`, `answer`: null), for
which the right decision is to abstain.

**Fields.** `rule`, `current` (the wrong name), `target` (the right name), `options` (candidates),
`answer` (index of `target` in `options`, or null when it is absent), `op`, `fold` (0--4; folds
are drawn by repository, and held-out names are disjoint from training), `inputs` (one model
input string per candidate: `[RULE] … [CUR] … [CAND] … [CTX] …`). Real cases add `repo`, `file`,
`context`, `licence` and `source_url`. In `merged_cases.jsonl` the real cases have `op` prefixed
with `data:`. In the baselines, `idx` is the row number in `merged_cases.jsonl`; `builtin` and
`lexical` are an index into `options`, or null when the ranker abstains.

**Licences.** The real cases quote three lines of upstream source, and each row keeps the
licence of that source. A case's licence is the `<license>` of the `package.xml` that contains
its file, or the repository's licence where there is none; every row records it in `licence`
and its repository in `source_url`. Cases under BSD, Apache, MIT or public domain are in
`real_cases.jsonl` (8,149). Cases under LGPL, GPL, AGPL or MPL are in `real_cases_copyleft.jsonl`
(2,174); those rows are distributed under their own copyleft licence, not under this dataset's
Apache-2.0/MIT. 551 cases are not published: 543 come from repositories with no licence, and 8
from a package with a custom licence. `merged_cases.jsonl` and the baselines include only the
permissive real cases. The numbers in the rosfix paper were measured on all 10,874 real cases
(27,330 merged), so results on the published files differ slightly.

**Corpus lists.** `corpus_{jazzy,humble,kilted,rolling,iron,extra}.json` list the repositories of
each rosdistro snapshot (with the rosdistro commit); `corpus_github.json` lists 1,960 ROS 2
repositories found by GitHub topic search that are not in rosdistro (searched 12 December 2026).

```python
from datasets import load_dataset
real = load_dataset("SohamW11/rosfix-knowledge-packs", "real_cases", revision="v0.2.9")
```

### In Databricks

A notebook reads the cases straight from this repository; no Databricks listing or account on
the data side is involved.

```python
%pip install datasets
from datasets import load_dataset
real = load_dataset("SohamW11/rosfix-knowledge-packs", "real_cases", revision="v0.2.9", split="train")
df = spark.createDataFrame(real.to_pandas())
```

To keep a copy, write `df` to a Unity Catalog table (`df.write.saveAsTable(...)`).
