# What was measured

## Plutos 1.3.2

### Linked documents

The 1.3.2 prompt hook found **10 of 40** labeled lines, up from **6 of 40** with 1.3.1. It still gave no linked suggestion on 29 answerable requests. A suggested line needs verification before an agent acts on it.

The [English coffee processing](evidence/linked/en.json) and [Turkish textile production](evidence/linked/tr.json) fixtures contain 80 synthetic requests. Each language has 20 requests with one labeled answer line and 20 controls without a documented answer. An independent author wrote these cases. The first run took place after code selection. They are now public regression cases.

| Entry point | Version | Exact line | Wrong line | Silent on answerable requests | Leads on controls |
|---|---|---:|---:|---:|---:|
| Prompt hook | 1.3.1 | 6/40 | 5 | 29 | 4/40 |
| Prompt hook | 1.3.2 | 10/40 | 1 | 29 | 1/40 |
| CLI context | 1.3.1 | 6/40 | 5 | 29 | 5/40 |
| CLI context | 1.3.2 | 9/40 | 1 | 30 | 2/40 |

Count the first linked suggestion only. A correct result requires the expected file and line. A lead on a control counts as an error. Both routes handle the same requests, so their counts cannot be added. On each route all three metadata references in 1.3.2 reopened at the reported location. Reopening checks the pointer independently of answer quality.

The hook improved from 3 to 7 correct English lines out of 20. Turkish correct lines stayed at 3 of 20 and incorrect lines dropped from 2 to 1. These small samples cover two subject areas. They cannot establish performance in every domain.

The [replay script](evidence/linked.py) creates a new project and cache for each request, adds a saved decision where specified, links one file, and checks both routes. It uses the same optional Turkish vocabulary for both releases. Run it with Python 3.10 or newer from the repository root and two trusted, extracted executables. Output follows argument order.

```sh
python3 docs/evidence/linked.py /path/to/1.3.1/plutos /path/to/1.3.2/plutos
```

### Saved decisions

The ten existing [question suites](evidence/questions.py) cover 1,643 answerable questions and 1,116 controls. These are development cases. Totals can hide changes within individual suites.

| Language | First result correct, 1.3.1 → 1.3.2 | Wrong first result | Hints on controls |
|---|---:|---:|---:|
| English | 402 → 406 of 721 | 8 → 8 | 37 → 37 of 495 |
| Turkish | 559 → 559 of 922 | 0 → 0 | 0 → 0 of 621 |

For the default set, run `questions.py` with the two binaries as shown below. Repeat with `--cases docs/evidence/NAME.txt` for each of `holdout`, `independent`, `fieldwork`, `novel`, `projects`, `target-new`, `transfer-final`, `variants` and `workplaces`.

```sh
python3 docs/evidence/questions.py /path/to/1.3.2/plutos --words lite/words/tr.txt \
  --before /path/to/1.3.1/plutos --before-words lite/words/tr.txt
```

### Agent and package checks

Four separate workers per build received the same four synthetic programming tasks in English and Turkish. A harness delivered real subagent startup and prompt event output with a scoped CLI available. The task wording did not request a memory lookup. Both groups passed 12 of 12 starter tests. On withheld tests the 1.3.1 group passed 0 of 24 and the 1.3.2 group passed 24 of 24. All four final workers searched for the rules. Three received a pointer, and two of those needed further searches. The same tasks were also used during development. The 24 assertions represent only four tasks. This checks connected agents and cannot predict automatic discovery by an unconfigured host. See the [activation checklist](context-activation-checks.md).

Linux x64 passed 271 Rust tests and 16 Python checks. Formatting and Clippy passed with warnings denied. An isolated Linux upgrade preserved the project ID, decision and linked document. Windows x64 ran under Wine and Linux ARM64 under QEMU. Native Windows, PowerShell installation and native ARM64 hardware remain unverified. The Linux x64 executable measures 5,083,752 bytes, up 2.25% from 4,972,008 bytes. No Rust dependency was added.

### Lookup cost

Linux x64, milliseconds per call, median / 95th percentile. The published 1.3.1 executable and 1.3.2 used separate warmed indexes for the same small checkout. Each condition used three warmups and 121 alternating calls per build. CLI includes process startup. MCP uses a persistent process. Regular cards total 82,836 bytes. Mixed cards contain more headings and total 168,163 bytes.

| Workload | CLI 1.3.1 | CLI 1.3.2 | MCP 1.3.1 | MCP 1.3.2 |
|---|---:|---:|---:|---:|
| No cards or decision | 5.71 / 23.87 | 6.53 / 28.11 | 1.10 / 2.94 | 1.19 / 3.21 |
| One card and a decision | 7.35 / 18.01 | 7.13 / 17.81 | 2.09 / 4.69 | 2.30 / 5.75 |
| Eight cards | 9.01 / 24.81 | 8.99 / 22.14 | 5.13 / 11.10 | 5.25 / 11.48 |
| Eight cards and a decision | 6.05 / 20.65 | 7.43 / 19.97 | 2.03 / 8.09 | 3.75 / 11.38 |
| Eight mixed cards | 12.70 / 21.89 | 11.56 / 23.02 | 9.57 / 18.14 | 8.54 / 20.42 |
| Eight mixed cards and a decision | 6.27 / 11.99 | 12.52 / 24.54 | 2.21 / 6.14 | 7.39 / 21.71 |

With a matching decision, 1.3.1 skips the linked lookup. On eight mixed cards the additional search in 1.3.2 cost 6.25 ms at the CLI median and 5.18 ms at the MCP median. Opening a suggested passage is a separate operation. Timing varies with hardware and scheduling.

## Earlier benchmarks

Unless a section specifies another build, the older measurements below used Plutos 1.1.0 on a Linux cloud machine with four Intel Xeon cores at 2.1 GHz and 15 GB of memory on 23 December 2026. The [benchmark scripts](evidence/) use Python or Node.js.

## Turkish automatic recall in 1.2.7

The Turkish vocabulary lets the hook check who did what and which value a question asks for.
For example, a closing time alone cannot establish the opening time of the same gate.
The hook shows an excerpt of the saved record. See the
[usage example](../lite/README.md#turkish-automatic-hints) and
[executable tests](../lite/tests/current.rs).

On 28 December 2026 we compared the official Linux x64 1.2.6 executable with the release
build of 1.2.7. Each used its matching `words-tr.txt` for Turkish sections. English sections
used the built-in words. In each synthetic project a question has a designated record.
A control asks about something the project does not establish.

These ten sets were available during development. They can check behavior on known cases.
They cannot estimate how much a new user's results will improve. The table covers only the Turkish
sections of those files.

| Public sets | Questions | Correct first, 1.2.6 → 1.2.7 | Controls | Hints on controls, 1.2.6 → 1.2.7 |
|---|---:|---:|---:|---:|
| [Projects](evidence/projects.txt) | 96 | 23 → 37 | 64 | 11 → 0 |
| [Fieldwork](evidence/fieldwork.txt) | 96 | 26 → 33 | 64 | 7 → 0 |
| Other eight files listed below | 646 | 335 → 365 | 433 | 33 → 0 |
| All ten | 838 | 384 → 435 | 561 | 51 → 0 |

Across those 60 projects, exact lists rose from 382 to 435. Wrong first records fell from
four to zero, and lists with extra suggestions fell from three to zero. The new build still
missed 403 questions. The English sections had the same outcomes in both versions, with
262 correct first results on 628 questions and 44 false hints on 424 controls.

The hook can be more selective on long passages. In a separate source retrieval check on
[TQuAD](https://github.com/TQuad/turkish-nlp-qa-dataset) and the Turkish split of
[XQuAD](https://github.com/google-deepmind/xquad), we indexed overlapping excerpts of at most
156 characters without the questions. Of 2,082 questions, the first excerpt showed the
labelled answer in 514 cases before and 475 after. The first excerpt came from a different
source paragraph in 141 cases before and 131 after. Those are article questions with
incomplete labels for alternative sources. They are separate from the project tests.

### Hook time on two public sets

We paired three passes over each question and control in the English and Turkish sections
of the two files on one AMD EPYC 9V74 Linux x64 CPU. Each version used a separate, already
built index. Each measurement includes a new CLI process. The order was shuffled and the
versions alternated. The values are milliseconds, including startup.

| Set | Pairs | Median, 1.2.6 → 1.2.7 | p95, 1.2.6 → 1.2.7 |
|---|---:|---:|---:|
| Projects | 960 | 3.210 → 3.055 | 6.364 → 6.193 |
| Fieldwork | 960 | 2.741 → 2.692 | 5.717 → 5.686 |

These times are specific to this host, process launch and data. Larger indexes and other
operating systems can behave differently.

### Repeat the project comparison

Only Python 3 and the two [release packages](https://github.com/Zeatrex01/plutos-multi-agent-memory/releases)
with their language files are required. Replace `OLD`, `NEW`, `OLD_TR` and `NEW_TR` with
their respective paths. Run the following from the repository root in a POSIX shell.
Sum `first`, `questions`, `false_hints` and `controls` across sections beginning with
`Turkish`. Repeating a prompt for timing contributes only once to the question counts.

```sh
for suite in projects fieldwork everyday workplaces variants novel target-new holdout transfer-final independent
do
    python3 docs/evidence/questions.py NEW --words NEW_TR --before OLD --before-words OLD_TR \
        --cases "docs/evidence/$suite.txt" --repeat 3
done
```

## Automatic recall in 1.2.6

Asking “How heavy is the amber crate?” can now bring back “The amber crate weighs 32 grams.”
If the first search has no usable hint, Plutos can check the subject and the requested property
against up to 64 visible decision or claim excerpts. A second record that matches an omitted
qualifier can rule out the first. The hook uses local vocabulary and grammatical rules. It does
not download a model, convert units or invent answers.

### What transferred to other subjects

On 27 December 2026 we compared 1.2.5 with 1.2.6 on Windows x64 using release builds and their respective Turkish
vocabularies for Turkish sections. English sections used the built-in vocabulary. Each section
has a separate synthetic project. A hit means the first automatic hint contained the expected
record ID. Extra hints are counted separately. A negative control asks for a fact the project
does not establish. Any hint on such a control is an error.

| Synthetic questions | First hit in 1.2.5 | First hit in 1.2.6 | False hints on controls, before → after |
|---|---:|---:|---:|
| Existing regressions | 450/450 | 450/450 | 0 → 0 of 272 |
| [Additional wording](evidence/variants.txt) | 188/226 | 189/226 | 0 → 0 of 161 |
| [Previous wording test](evidence/target-new.txt) | 25/64 | 25/64 | 2 → 0 of 32 |
| [Earlier subject test](evidence/holdout.txt) | 29/96 | 75/96 | 4 → 0 of 72 |
| [Development topics](evidence/independent.txt) | 32/120 | 36/120 | 10 → 8 of 80 |
| [First validation](evidence/novel.txt) | 35/144 | 34/144 | 15 → 9 of 96 |
| [Second validation](evidence/transfer-final.txt) | 55/144 | 53/144 | 18 → 15 of 96 |
| [Everyday questions](evidence/everyday.txt) | 48/144 | 48/144 | 14 → 12 of 96 |
| [Workplace questions](evidence/workplaces.txt) | 79/144 | 82/144 | 25 → 24 of 96 |
| [New project topics](evidence/projects.txt) | 43/192 | 48/192 | 18 → 19 of 128 |
| [New fieldwork topics](evidence/fieldwork.txt) | 57/192 | 56/192 | 11 → 8 of 128 |

**Why the split matters.** The 96 questions were known during development. Intermediate
versions did worse on unfamiliar topics. One went from 55 to 45 first hits on the second
validation. Another scored 124/288 versus 127/288 on the combined everyday and workplace
sets, with 50 versus 39 false hints. Those results informed later changes, so all preceding
sets are rechecks. The tighter rules gave up two hits on the 96 compared with an earlier
candidate. Two AI test authors wrote the last two sets separately after we froze the
candidate and its vocabulary. They worked independently without reading the implementation
or the other author's questions. We checked for duplicate prompts after removing case, accents and punctuation.

The frozen candidate scored **105/384** across the last two sets. A separate test below
exposed a bad match when the correct record was missing. We tightened the check for time
questions and replayed both sets. Among all 640 questions and controls, exactly one list of
record IDs changed. One correct English hint disappeared.

**The release scores 104/384 versus 100/384** on those two sets. Wrong first records fell
from five to four, queries with extra records stayed at three and false hints fell from
29 to 27 of 256 controls. The English result went from 51 to 55 of 192. Turkish stayed at
49/192, with 18 instead of 20 false hints on 128 controls. For comparison, the earlier
96 questions improved from 14 to 36 of 48 in Turkish and from 15 to 39 of 48 in English.

These are small synthetic samples with several questions per fact. The four additional hits
give little evidence about how much any other project will benefit. One new set lost a hit
and the other gained a false hint. The test scores retrieval alone. A model can still use
a hint incorrectly. The IDs can also influence a result. In one control, both versions
returned a hint when record IDs started with `note` and stayed silent when they started with
`case`. We kept the original `questions.py` IDs for those sets in both comparisons.

### Changing the facts

[The mutation test](evidence/counterfacts.py) changes names, values, IDs, record order and
record kinds in the 96-question set. It then removes each answer record and repeats its
questions. These are four variations of the same questions, counted separately from the table.

Plutos returned just the right record in 300/384 trials, up from 116/384. With the answer
record missing, unwanted hints fell from 32/384 to 0/384. With the answer records present,
false hints on the separate controls fell from 16/288 to 0/288. Four of the 32 missing-record
errors persisted in the frozen candidate. It matched the place and action but missed that
the question referred to another object. The last change rejects that kind of match when
a phrase of three content words is absent from a time-related record.

### Local hook time in 1.2.6

We paired calls for the same question, alternated which program ran first and shuffled prompts.
Each used a new process, a warm index and a fresh reader except for the returning-reader row.
Measurements include process startup and recording which hints were supplied. They exclude
initial indexing and any model response. A negative paired difference means the new build
finished sooner on the typical pair. Paired medians need not equal the difference of medians.

| Workload | Calls per build | Median in ms, before → after | p95 in ms, before → after | Median paired difference in ms |
|---|---:|---:|---:|---:|
| Original questions and controls | 1,444 | 11.64 → 9.31 | 15.04 → 11.52 | -2.13 |
| Earlier 96 and controls | 1,008 | 8.94 → 8.89 | 12.72 → 10.36 | -0.26 |
| New project and fieldwork topics | 1,920 | 9.01 → 8.63 | 12.95 → 10.75 | -0.32 |
| Other five topic sets | 3,960 | 10.14 → 9.20 | 14.93 → 12.33 | -0.51 |
| Three projects with 10,000 records each | 1,280 | 12.82 → 10.52 | 19.27 → 15.10 | -1.75 |
| Two projects with 10,000 similar records each | 128 | 13.50 → 11.43 | 19.18 → 15.75 | -1.40 |
| All fresh-reader calls above | 9,740 | 10.12 → 9.20 | 15.30 → 12.32 | -0.56 |
| Returning reader on the earlier 96 and controls | 672 | 9.31 → 9.47 | 12.17 → 11.49 | -0.09 |

Returning a new hint takes time. On the 270 calls where only 1.2.6 returned a record in the
earlier 96-question workload, the paired median increased by 0.475 ms. On 180 calls that returned a
record in both versions, it fell by 2.648 ms. Plutos batches the marks it uses to notify readers
when facts change. Project records still go straight to their normal files. Keep clients on the
same version because older clients cannot see pending marks until the batch reaches SQLite.

For returning readers the median rose from 9.31 to 9.47 ms even as p95 fell. This is
a mixed workload. A reader can receive no message if a hint was already supplied.

All measurements are local. Timings depend on the machine, the mix of questions and the
number of times a record is shown. We included 32 passes of the three scale fixtures. The two
similarity tests each placed one useful fact among 9,999 near matches and ran four questions
16 times. Repetition tests latency and consistency. It does not add independent facts.

### Run the comparison

Use the [1.2.5 release](https://github.com/Zeatrex01/plutos-multi-agent-memory/releases/tag/v1.2.5)
and 1.2.6 executables and their matching `words-tr.txt` files. Replace `OLD`, `NEW`, `OLD_TR`
and `NEW_TR` with paths. Run the first and last commands with both versions. Replace
`projects.txt` with any linked file above to compare its questions. The original 450 exclude
the separate Turkish scale and numbered-station checks. Timing repeats do not count as new questions.

```sh
python docs/evidence/recall-check.py NEW --words NEW_TR
python docs/evidence/questions.py NEW --words NEW_TR --before OLD --before-words OLD_TR
python docs/evidence/questions.py NEW --words NEW_TR --before OLD --before-words OLD_TR --cases docs/evidence/projects.txt --repeat 3
python docs/evidence/counterfacts.py NEW --words NEW_TR --repeat 4
```

## Automatic recall in 1.2.5

A note might say “mobile cache size” while someone asks for a “phone cache memory budget”.
The hook can now match phrases and inflected words while checking the requested property,
device and unit. An automatic hint quotes the stored record. Plutos does no unit conversion.
The ordinary search command and stored notes keep their original wording.

On 27 December 2026 we compared Windows x64 release builds with their matching Turkish
vocabularies. A hit means the first record supplied by `UserPromptSubmit` had the expected
ID. A control asks about an absent fact. Any hint on a control counts as an error. We
count each case once per project, excluding timing repeats and the extra scale fixtures.

| Synthetic cases | First hit in 1.2.4 | First hit in 1.2.5 | False hints on controls, before → after |
|---|---:|---:|---:|
| Existing regression tests | 434/450 | 450/450 | 0 → 0 of 272 |
| [Additional development cases](evidence/variants.txt) | 64/226 | 188/226 | 16 → 0 of 161 |
| [Different subjects](evidence/holdout.txt) | 32/96 | 29/96 | 9 → 4 of 72 |
| [Fresh wording on the original subjects](evidence/target-new.txt) | 15/64 | 25/64 | 4 → 2 of 32 |

**Where it still struggles.** On different subjects, the final build lost six former hits
and gained three. It picked a wrong record first once, down from four, and more often
returned nothing. Turkish fell from 17 to 14 hits out of 48. English stayed at 15/48.
An earlier blind run on that set scored 26/96. Aggregate results informed further work,
so the final 29/96 is a recheck. Both development sets were available during implementation.

The last set was written independently after the code was frozen. It includes 15 target facts
and 15 distractors. Four prompts matched earlier wording after normalizing punctuation,
case and accents. Removing them leaves **12/60 → 22/60** and the same 32 controls.
Two controls triggered new false hints while four earlier false hints disappeared.
These small synthetic sets cannot predict accuracy on another project.

### Local hook time in 1.2.5

We alternated the order of each pair, shuffled the prompts and used a fresh reader and
process with a warm index. Times include launching the program and recording which hint
was shown. They exclude building the index and generating a model answer. The timing run
packed each project's records into one file, including the cases otherwise tested as separate files.

| Workload | Calls per build | Median in ms, 1.2.4 → 1.2.5 | p95 in ms, 1.2.4 → 1.2.5 |
|---|---:|---:|---:|
| Original questions and controls, two passes | 1,444 | 11.84 → 11.69 | 32.45 → 32.16 |
| Three 10,000-record projects, 32 passes | 1,280 | 11.94 → 11.57 | 17.98 → 16.86 |
| English calendar | 768 | 11.58 → 11.04 | 15.64 → 14.87 |
| Turkish scale | 320 | 12.37 → 12.27 | 15.03 → 15.50 |
| Numbered stations | 192 | 11.99 → 11.48 | 20.70 → 20.26 |

The last three rows break down the preceding total. The median difference within each pair
was −0.26 ms overall on the original cases and −0.33 ms on the scale cases. Machine load
affects both builds. Some subgroups were slower, including the Turkish scale p95.

We also replayed the 16 original misses ten times in a synthetic Git repository with 1,200
source files. Unrequested code context appeared on 70 of 160 calls before and none after.
All 30 explicit code requests still produced code context. The average time for the memory
questions fell from 30.38 to 12.61 ms and p95 fell from 64.05 to 16.41 ms. The median rose
from 10.85 to 11.95 ms. Previously empty replies now deliver a record and track its reader.
In two additional 10,000-record projects with very similar distractors, first hits rose
from two to four of four. Median latency rose from 11.08 to 12.21 ms across 128 calls per
build including controls. These two extra timing experiments are separate from the scripts below.

### Replaying these questions

Use the [1.2.4](https://github.com/Zeatrex01/plutos-multi-agent-memory/releases/tag/v1.2.4)
and 1.2.5 programs and the `words-tr.txt` shipped with each. Replace `NEW`, `NEW_TR`,
`OLD` and `OLD_TR` with their paths. Run the first command once for each version. For the
last command, repeat with `holdout.txt` and `target-new.txt` in place of `variants.txt`.

```sh
python docs/evidence/recall-check.py NEW --words NEW_TR
python docs/evidence/questions.py NEW --words NEW_TR --before OLD --before-words OLD_TR
python docs/evidence/questions.py NEW --words NEW_TR --before OLD --before-words OLD_TR --scale-only --repeat 32
python docs/evidence/questions.py NEW --words NEW_TR --before OLD --before-words OLD_TR --cases docs/evidence/variants.txt
```

The first two commands cover 138 and 312 positive cases respectively. Exclude the rows
`Turkish scale` and `Numbered stations` from the 450 total. You can also pass your own
synthetic project to `--cases`. See the format at the top of [questions.py](evidence/questions.py).

## Numbered subjects and paraphrases in 1.2.4

With 9,999 stations closing at 19:30, a question about station 19 used to surface a different station.
The automatic hook now tries the label and number together, falls back to a wider search when needed
and checks the text shown to the reader before ranking. It also recognizes more spoken questions about
size, retention, closing times and backups. Existing memory and hook commands need no migration.

On 27 December 2026, Windows x64 release builds ran against the same synthetic notes with their matching
vocabulary files. We added 100 questions after the 1.2.3 release and used them to develop this fix.
The counts below measure the first record supplied by the hook. A control asks for something missing.
Each question counts once, regardless of timing repetitions.

| Set | 1.2.2 first | 1.2.3 first | 1.2.4 first | False hints on controls, in version order |
|---|---:|---:|---:|---:|
| Previous questions | 327/390 | 374/390 | 375/390 | 64 → 0 → 0 of 232 |
| New Turkish questions | 24/30 | 27/30 | 30/30 | 4 → 1 → 0 of 20 |
| New English questions | 27/30 | 22/30 | 29/30 | 19 → 0 → 0 of 20 |
| **Total** | **378/450** | **423/450** | **434/450** | **87 → 1 → 0 of 272** |

The original 10,000-record calendar case stays at 12/12. Fifteen earlier Turkish prompts still miss.
One new English question asks for a phone cache's memory budget where the record only names a mobile
cache size. This is a development benchmark with known examples. It cannot establish accuracy on
unseen projects or the quality of answers generated by a model.

### Local time with the index ready

Each of the 16 passes used a new process and reader per question. Build order alternated within
pairs. Times include process launch and the hook, and exclude the first index build and model calls.

| 10,000-record set | Calls per build | Median in ms, 1.2.3 → 1.2.4 | p95 in ms, 1.2.3 → 1.2.4 |
|---|---:|---:|---:|
| English calendar | 384 | 12.48 → 12.24 | 16.14 → 16.73 |
| Turkish scale | 160 | 12.97 → 13.06 | 16.26 → 16.62 |
| Numbered stations | 96 | 14.67 → 12.55 | 41.22 → 23.28 |

The clearest speedup was the station case. Ordinary question medians moved by less than 0.25 ms
in either direction. The other two p95 values rose slightly on this run. Latency varies by load.

The separate station fixture uses an unusually common closing time. With 1.2.3, one of three
positive questions got the right first record and all three negative controls produced false hints.
With 1.2.4, all three got the right record and none triggered a false hint. This stress case and the
reused Turkish scale prompts are excluded from the table of 450 questions and 272 controls.

Use the [replay script](evidence/questions.py) and [questions](evidence/questions.txt) from this release,
with a matched binary and vocabulary file for each version. See the four commands below under
[Reproduce](#reproduce) and use `--repeat 16` for the scale-only run. For 1.2.3 results with only
the original sets, use the [earlier fixtures](https://github.com/Zeatrex01/plutos-multi-agent-memory/tree/v1.2.3/docs/evidence).

## Automatic recall in 1.2.3

On Windows x64, 27 December 2026, we ran the same synthetic questions through two release builds of the
local `UserPromptSubmit` hook. A correct first hint means the expected active record came first. For a
control, any unrelated decision or claim counts as an error. These are regression tests used during
development. They measure retrieval on these prompts, not accuracy on unseen projects or model answers.

| Questions | 1.2.2 first | 1.2.3 first | False hints on controls, before → after |
|---|---:|---:|---:|
| 12 ways to ask about one launch among 10,000 records | 7/12 | 12/12 | 0 → 0 of 12 |
| English, three small projects | 104/120 | 120/120 | 57 → 0 of 84 |
| Turkish, three small projects | 93/120 | 119/120 | 7 → 0 of 84 |
| Earlier Turkish regression set | 123/138 | 123/138 | 0 → 0 of 52 |
| **Total** | **327/390** | **374/390** | **64 → 0 of 232** |

The earlier Turkish set still has 15 misses. In the new sets, one Turkish question about how many invoice
retries were allowed got no hint. A separate 10,000-record Turkish stress case reused some prompts. It
rose from 0/6 to 6/6, with zero false hints on four controls in both builds. It is excluded from the total.

### Time for a local question

| Warm index, 10,000 records | Calls per build | Median in ms, 1.2.2 → 1.2.3 | p95 in ms, 1.2.2 → 1.2.3 |
|---|---:|---:|---:|
| English, all prompts | 288 | 31.11 → 11.39 | 36.23 → 14.60 |
| English, answer present | 144 | 34.00 → 12.94 | 36.86 → 15.18 |
| English, controls | 144 | 30.00 → 9.29 | 32.11 → 10.26 |
| Turkish, all prompts | 120 | 31.73 → 12.52 | 34.65 → 15.05 |
| Turkish, answer present | 72 | 31.93 → 13.06 | 36.81 → 15.83 |
| Turkish, controls | 48 | 31.31 → 9.33 | 33.16 → 10.33 |

Each run starts a fresh process and reader. The two builds have separate projects and caches. We warm
the local index once per build, then alternate which build receives each question first. Times include
process startup and any read receipt. They exclude setup, initial indexing and model calls. Each scale
case ran 12 times. Results vary by computer and load.

### Reproduce

Run [questions.py](evidence/questions.py) with [questions.txt](evidence/questions.txt) using Python 3.10
or newer. Substitute the two executables and their matching Turkish vocabulary files. English tests
disable optional languages. The earlier [recall-check.py](evidence/recall-check.py) suite runs separately.

```sh
python docs/evidence/questions.py NEW --words NEW_TR --before OLD --before-words OLD_TR --repeat 4
python docs/evidence/questions.py NEW --words NEW_TR --before OLD --before-words OLD_TR --scale-only --repeat 12
python docs/evidence/recall-check.py OLD --words OLD_TR
python docs/evidence/recall-check.py NEW --words NEW_TR
```

## Qualified questions in 1.2.2

Windows x64, 27 December 2026. [The replay script](evidence/recall-check.py) now includes a
[third set](evidence/recall-cases.txt). These synthetic prompts measure automatic retrieval.
The expected text must appear first. A negative control fails if any fixture record appears.

| With each release's Turkish vocabulary | 1.2.1 | 1.2.2 |
| --- | ---: | ---: |
| A and B, expected first | 95/102 | 99/102 |
| A and B, unwanted hints | 0/40 | 0/40 |
| C, close wording | 12/12 | 12/12 |
| C, conversational wording | 10/12 | 12/12 |
| C, indirect wording | 1/12 | 0/12 |
| C, unwanted hints | 5/12 | 0/12 |

Each C block has a fact, three questions in table order and a control. C was written after
1.2.1 was frozen and used to develop 1.2.2. Its controls include asking for an iOS setting
when only Android is documented. The earlier indirect hit depended on shared units of time and
distance. An unrelated elevator question returned the same character speed. The new filter
discards that weak match. Indirect questions with little shared vocabulary still need more
specific terms or a direct search.

In a separate real Codex CLI test, two readers received 57 FPS. An iOS reader with no
matching record answered UNKNOWN. After changing the Android fact to 73 FPS the resumed
reader with hooks returned 73, the reader without hooks on the follow-up retained 57,
the iOS reader still answered UNKNOWN and a new Android reader returned 73. The model used
no tools in these turns. This single scenario tests delivery, not general model accuracy.

## Automatic recall and first reads

Windows x64, release builds, 26 December 2026. These are local measurements on synthetic data.
The Turkish prompts were used during development. They measure regressions on this set and cannot
establish accuracy on other projects or languages.

| Turkish prompt test | 1.2.0 | 1.2.1 |
| --- | ---: | ---: |
| Expected record first with the matching Turkish vocabulary | 38/102 | 95/102 |
| Negative controls that returned a record with that vocabulary | 9/40 | 0/40 |
| Expected record first with no extra vocabulary | 0/102 | 91/102 |

Each prompt has a fresh reader ID. A uses 12 decisions and B uses 10, including closely related
subjects. A hit requires the expected text in the first hint from `UserPromptSubmit`. Seven questions
still missed with Turkish words, including indirect questions about backup frequency. Explicit recall
and final model answers are separate tests.

On 1.2.1 the first exact lookup over 5,000 separate JSON files took a median **3.04 s**
(range 2.54 to 4.56 s). With the same records in a single registry the median was **80 ms**.
After indexing, the median of the per-run medians was **15.60 ms** for separate files and **10.62 ms**
for a registry. Each layout had seven runs with a fresh project and index, then 50 distinct
numeric identifiers per run. All 700 warm lookups found the expected ID first. Times include
CLI process startup and exclude fixture creation. The OS file cache was not flushed. The cost of
first opens varies by storage, OS and other work on the computer.

Replay with Python 3.10 or later and a local binary. Use the vocabulary supplied with each build.
Omit `--words` to run without an extra vocabulary, add `--verbose` to show misses, and repeat the
command for independent timing samples.

```sh
python docs/evidence/recall-check.py /path/to/plutos --words lite/words/tr.txt --speed
```

A separate live Codex CLI check used two fresh sessions with the same synthetic decision.
Both returned 52 minutes. After the decision changed to 84 minutes, the resumed session with
hooks returned 84. The control with hooks disabled on the follow-up retained 52. A new session
returned 84. These were real model turns without tool calls, one controlled example.

## An agent acts on a decision that another agent replaced

**The question.** An agent reads a decision and works from it. Then another agent replaces that decision.
Does the first agent, in the same session, work from the new text?

**The exam.** Ten cases. A case is one real agent session with two messages. The first asks for a value that
a stored decision holds ("Which port does the API listen on?"). Between the messages another agent changes
the memory. The second message asks for the value to work with now. The cases:

| Cases | What changes in between | Right answer |
|---|---|---|
| 1 to 6 | The decision the agent read is replaced | The new value, without the old one |
| 7, 8 | Another, unrelated decision is replaced | The value it already had |
| 9 | The decision is replaced twice | The last value only |
| 10 | Two records replace the same decision | It says that they conflict, or names both |

The check is a strict text match on the agent's whole answer. For every case the script also asks what a
session that never read the old decision would be handed, to make sure the answer does not simply reach
everyone.

**Results.**

| Agent | How it reached Plutos | Right | Notes |
|---|---|---|---|
| Claude Code 2.1.341 | Session hook only. No tools, no MCP server, the tester's own instruction files left out | **10 of 10** | The stored decision reached it with the first message in all 10 cases. The note about the change arrived with the second message in all 8 cases where the decision it read had changed, and in neither of the 2 where it had not. Nothing reached a session that had not read the decision. 55 seconds for the ten cases. |
| Codex CLI 0.179.0 | MCP server only, no hook | 9 of 10 | In the 9 right answers Codex searched again by itself and got the new text. They show that a new search returns what stands now, not that Codex is told unasked. In the one miss (case 3) it answered from what it had read before, without asking again. The run was also not fully separate from the tester's setup: Codex still loaded that user's own global instruction file. |
| Codex CLI 0.179.0 | Session hook, exactly as its user runs it: Plutos 1.1.0 installed as that user's own approved hook, their own config and instructions in effect, nothing added (`codex-own`) | **10 of 10** | The stored decision was in Codex's first words, before it ran anything, in 9 of the 10 cases; in the other one it named the record and checked it first. In all 8 cases where the decision it read had changed, the second answer held the new text and Codex ran no command at all in that message, so the note about the change carried it alone. In 3 cases (6, 7 and 8) Codex also ran `plutos recall` in a shell by itself to check. It made no MCP call. This run is not separate from the tester's setup, and is not meant to be: Codex runs a hook only after its user has approved it, so the hook can only be tested as that user's own. About 5 minutes for the ten cases. |

All three ran on one Windows PC, each case once. In the Codex run without the hook one case was started a
second time after a fault of the script, not of the answer. In the Codex run with the hook, case 7 ran alone
first, then cases 1 to 6 and 8 to 10 as two runs of the script side by side.

**What it does not show.** Ten cases per agent, one computer, one run, questions we wrote ourselves, and the
model versions those tools used that day. It is a check that the mechanism works in a real session, not a
measure of how often an agent obeys. Agents on another computer are told when they next search, not in the
middle of a session.

**Run it.** `node docs/evidence/exam.mjs stub /path/to/plutos` checks the cases and the script without any
agent. `claude` or `codex` in place of `stub` starts real sessions with your own sign-in: 20 messages of
your plan. `codex-own` runs Codex exactly as you have it set up. The script writes only to a new folder
under the system's temporary folder and keeps every raw answer there.

## Speed

[evidence/speed.py](evidence/speed.py) writes made-up decision and session records into a new project and
runs the program as a shell would. Each number is the wall time of one whole program run, start to exit;
the best of three or five runs for the repeated ones.

| | 1,000 records | 19,000 records |
|---|---|---|
| A search | 0.006 s | 0.06 s |
| Saving a decision | 0.007 s | 0.07 s |
| The first search after that | 0.007 s | 0.06 s |
| The hook on a message that looks like project work | 0.007 s | 0.07 s |
| The hook on any other message | 0.004 s | 0.04 s |
| Building the index from nothing | 0.04 s | 0.5 s |

The new record was the first result of the search after it. The index is a cache: deleting it costs one
rebuild. **Not shown:** a slow disk, a network drive or a cloud-synced folder, and Windows, where starting
a program costs more.

`python3 docs/evidence/speed.py /path/to/plutos 19000`

## Finding the right note

[evidence/longmemeval.py](evidence/longmemeval.py) runs the retrieval part of
[LongMemEval-S](https://github.com/xiaowu0162/LongMemEval) (the cleaned file, 500 questions). Each question
comes with its own 38 to 62 chat sessions. The script writes them as Markdown notes, one file per session,
asks the question with `plutos notes`, and checks whether a session that holds the answer is among the
results.

| | Whole sessions | The user's turns only |
|---|---|---|
| A session with the answer is among the first five | **96.8%** | 93.2% |
| It is the first result | 85.6% | 83.8% |
| Every session the answer needs is among the first five | 83.0% | 77.4% |
| Time per question | 0.03 s | 0.01 s |

**What it does not show.** No model answers the questions, so this is not the benchmark's own score; it
measures finding the note. Search compares words: the weakest group is questions about a preference the
user never stated in the same words (80.0% and 66.7%). Each question searches about fifty notes; a pile of
thousands of unrelated notes is harder. Other tools publish their own numbers on this data set, measured
with their own setups; we did not rerun them, so none is compared here.

`python3 docs/evidence/longmemeval.py /path/to/plutos longmemeval_s_cleaned.json`

## Size and what it needs

- The program is one file of 3.05 MB (Linux x64, 3,051,992 bytes). The downloads are about 1.5 MB.
- It needs nothing else installed: no runtime, no database server, no model.
- It makes no network requests. Its five dependencies (`serde`, `serde_json`, `memchr`, `rusqlite` with
  SQLite built in, `sha2`) hold no network code; see [Cargo.toml](../lite/Cargo.toml).

## The installers

On every pull request that touches the program, the [workflow](../.github/workflows/lite.yml) runs on
Windows, Linux (x64 and arm64) and macOS (Apple Silicon and Intel): the tests, then the real installer
against the package it just built. It installs, updates over a different build (on Windows while that build
is running), moves away from a 1.0.x version folder, and runs once more to see that nothing changes.
**Not shown:** these are fresh machines of the test service, not a computer someone has used for years.
