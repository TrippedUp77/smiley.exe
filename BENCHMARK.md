# RC7 and RC6 local observations

Each build ran ten cycles on the same Windows desktop at 3840 × 2400 and 300% scaling. Test-Cycles.ps1 alternated the same silent MP4 and WebM excerpts. Each cycle replaced the previous player, paused and resumed the same PID, opened the manager, sampled after 1.15 seconds and closed it. The host stayed alive. The manager and video rows sample fresh processes. Memory figures are arithmetic means of the ten snapshots in MiB. Handles and threads show observed ranges.

| Build | Process | Private | Working set | Handles | Threads |
|---|---|---:|---:|---:|---:|
| RC6 | Host | 2.09 | 12.85 | 183–184 | 6–7 |
| RC7 | Host | 2.16 | 13.32 | 187–188 | 6–7 |
| RC6 | Manager | 2.80 | 18.02 | 208 | 6 |
| RC7 | Manager | 2.61 | 15.78 | 183 | 6 |
| RC6 | Video | 82.59 | 100.51 | 673–704 | 22–28 |
| RC7 | Video | 81.93 | 99.85 | 675–702 | 22–28 |

Host handle counts went from 183 to 184 for RC6 and 187 to 188 for RC7. The new host averaged 0.07 MiB more private memory. A separate four-cycle grid scroll check ended at 8.47, 8.47, 8.50 and 8.50 MiB private. No long-term inference is warranted. Release binaries ran in an isolated profile with automatic networking disabled. Other desktop and development tasks were active. The candidate samples precede the last drag timer and download-test refinements. No speedup is claimed.

## Earlier records

# Smiley 0.4.0-rc.1 · Local engineering measurements

These short checks inform owner validation. There is no release performance claim. The historical owner-tested TMOG snapshots of 36.9 MB for Smiley and 615 MB for Lively came from a separate 0.2.1 session. Lively was never part of the measurements below.

## Paired workload checks

Windows x64, 3840 × 2400, 300% display scaling. Two sequential rounds per build using the same isolated library. Test-Workloads.ps1 ran the existing 0.3.2 binaries first and then the candidate. Tray means an idle host. Library adds the open manager. Both have no wallpaper. Native uses RedRaptor, Video the kitten MP4 at neutral levels and Web the Fluids wallpaper. These three use the host with the library closed and automatic coverage pause disabled.

Each row has six observations after five seconds of warm-up. The one-second sleep plus counter collection gives the elapsed seconds shown. Engine includes the host and any open manager. Total adds the player and, for Web, WebView2 descendants found at the start of sampling. Working set (WS) and private bytes (P) are sample means in MiB, summed across processes. Shared pages may count more than once. CPU is the processor time delta over elapsed time, with one logical core at 100%. Zero indicates no measured tick. GPU is the highest instantaneous process-engine percentage sampled across the group. Engine-only GPU counters were unavailable throughout. A dash means no counter.

| Build | Case and round | s | Engine WS | Engine P | Engine CPU % | Total WS | Total P | Total CPU % | Peak GPU % |
|---|---|---:|---:|---:|---:|---:|---:|---:|---:|
| 0.3.2 | Tray 1 | 6.8 | 12 | 2.03 | 0 | 12 | 2.03 | 0 | — |
| 0.3.2 | Tray 2 | 6.8 | 13.51 | 2.06 | 0 | 13.51 | 2.06 | 0 | — |
| 0.3.2 | Library 1 | 6.9 | 34.94 | 8.55 | 0 | 34.94 | 8.55 | 0 | — |
| 0.3.2 | Library 2 | 7 | 36.16 | 8.84 | 0 | 36.16 | 8.84 | 0 | — |
| 0.3.2 | Native 1 | 7.2 | 13.38 | 1.97 | 0 | 148.41 | 117.15 | 2.18 | 10 |
| 0.3.2 | Native 2 | 6.9 | 13.51 | 2.06 | 0 | 142.96 | 116.48 | 0.45 | 8 |
| 0.3.2 | Video 1 | 7.1 | 13.46 | 2.04 | 0 | 133.09 | 106.13 | 3.54 | 21 |
| 0.3.2 | Video 2 | 6.9 | 13.51 | 2.06 | 0 | 133.58 | 106.92 | 5.87 | 20 |
| 0.3.2 | Web 1 | 7.7 | 13.51 | 2.12 | 0 | 758.76 | 495.54 | 44.08 | 69 |
| 0.3.2 | Web 2 | 7.7 | 13.51 | 2.06 | 0 | 802.48 | 539.15 | 28.13 | 72 |
| RC1 | Tray 1 | 7 | 12.7 | 2.02 | 0 | 12.7 | 2.02 | 0 | — |
| RC1 | Tray 2 | 6.8 | 14.01 | 2.08 | 0 | 14.01 | 2.08 | 0 | — |
| RC1 | Library 1 | 6.9 | 34.21 | 8.32 | 0 | 34.21 | 8.32 | 0 | — |
| RC1 | Library 2 | 6.9 | 34.47 | 8.66 | 0 | 34.47 | 8.66 | 0 | — |
| RC1 | Native 1 | 6.9 | 13.84 | 1.97 | 0 | 143.19 | 117.82 | 0 | 0 |
| RC1 | Native 2 | 7 | 14.01 | 2.08 | 0 | 143.48 | 119.39 | 0 | 0 |
| RC1 | Video 1 | 6.9 | 13.98 | 2.09 | 0 | 134.54 | 106.37 | 4.96 | 21 |
| RC1 | Video 2 | 7.1 | 14.02 | 2.08 | 0 | 135.53 | 108.14 | 8.11 | 21 |
| RC1 | Web 1 | 7.8 | 14.03 | 2.16 | 0 | 767.36 | 503.22 | 45.51 | 46 |
| RC1 | Web 2 | 7.8 | 14.02 | 2.08 | 0 | 772.59 | 509.69 | 20.78 | 52 |

Native resource runs recorded zero CPU and GPU for RC1. The player can idle behind covered windows. Treat these rows as inconclusive for active rendering. Neutral MP4 CPU was higher in both RC rounds. The filter is bypassed at neutral, and two short runs with other desktop activity cannot establish the cause or exclude a regression. Repeat with controlled visibility and power state. Fluids varies substantially between runs.

## Stability and timing

Filtered WebM used 110% brightness and 60% saturation. Over 154.3 seconds and 111 observations, host private memory remained at 2.02 MiB at both endpoints with 186 handles throughout. Player private memory moved from 99.88 to 99.93 MiB and handles from 688 to 665 (range 664–688). Total mean WS was 135.95 MiB, private memory 101.84 MiB, CPU 8.41% and peak GPU sample 20%. This bounds short-term growth only. A separate four-cycle scroll check measured 8.15, 8.15, 8.18 and 8.18 MiB of manager private memory after release.

In the separate native interaction test, full-size renderer probe intervals in milliseconds were 16.679 median and 18.243 p95 for Amber (474 intervals) and 16.658 and 18.420 for RedRaptor (592). Amber included a deliberate pause with a 3.17 s gap. These are internal intervals, not scan-out timestamps. No matching 0.3.2 native timing trace was captured in this pass.

## Presented video observations

Test-VideoFrames.ps1 used a 3840 × 2400 presentation window and sampled 3,200 pixels of its central 320 × 160 area after DwmFlush. The player does no CPU readback. Each capture excludes the first 600 ms for black-frame detection. A peak RGB mean below 10 counts as black on these known nonblack clips. Near each eligible seek we also required at least five distinct sampled hashes in a 750 ms window. Timing is approximate. Hash changes cannot distinguish repeated source frames from dropped presentations, and short flashes between samples can escape detection.

| Build and mode | Clip | Samples after warm-up | Seek windows checked | Black | Change interval p50 / p95 / max, ms |
|---|---|---:|---:|---:|---:|
| 0.3.2 neutral | MP4 | 457 | 4 | 0 | 33 / 51 / 67 |
| 0.3.2 neutral | Noise WebM | 457 | 7 | 0 | 49 / 53 / 67 |
| RC1 neutral | MP4 | 457 | 4 | 0 | 33 / 51 / 67 |
| RC1 neutral | Noise WebM | 457 | 7 | 0 | 49 / 52 / 133 |
| RC1 adjusted | MP4 | 432 | 8 | 0 | 18 / 49 / 58 |
| RC1 adjusted | Color WebM | 457 | 8 | 0 | 17 / 34 / 65 |
| RC1 adjusted repeat | MP4 | 517 | 9 | 0 | 17 / 35 / 52 |
| RC1 adjusted repeat | Color WebM | 515 | 8 | 0 | 17 / 49 / 52 |

Neutral sampled hash sets matched across builds, with 44 distinct hashes for MP4 and 15 for noise WebM. RC1 had a single longer WebM hold. The first adjusted MP4 capture contained 26 unusual hashes clustered within one second. The cause is unknown. The repeat had 44 distinct hashes across the full capture. Adjusted playback used 125% brightness, 140% saturation and 1.5× rate on a 1.5-second excerpt and its WebM transcode. Neutral playback used 1×. Timing and motion differ between fixtures. No direct speed comparison is warranted.

On the adjusted repeat, changing brightness from 100% to 50% reduced average sampled RGB intensity from 96.42 to 47.90 on WebM and 94.70 to 46.87 on MP4. Saturation at zero brought measured channel differences to zero. Reset restored mean intensities of 96.98 and 95.56 and nonzero color on the same player PIDs. Motion and sampling phase affect the exact numbers.


## Matched native-wallpaper comparison — December 25, 2026 (RC2)

Windows 11 Home build 26300, Intel Core Ultra 7 258V, Intel Arc 140V, 3840 × 2400 display. Smiley 0.4.0-rc.2 installed per user; Lively 2.2.1.0 installer edition. Both ran the exact same public RedRaptor Input Fix native executable (SHA-256 `DD3205E11AFB1C24E8FDBE5654A520CDC999FCE1312E68D7744E05A64E4E2B38`). One engine at a time, Smiley first then Lively. Two sequential rounds for each mode; five-second warm-up and nine observations separated by approximately one second plus counter collection (11.2–11.7 s observed per round). Smiley's background manager was closed; Lively's library was hidden with its documented CLI. Open-library mode added the respective management UI. Both restored original selections and settings after testing. No wallpaper assets are included.

Engine = Smiley host plus manager if open, or Lively process, watchdog plus WinUI if open. Native renderer measured separately. Working set and private bytes, in MiB, are process sums (shared pages can be counted more than once). CPU percentages use one logical core as 100%; GPU peak is the largest reported instantaneous individual process-engine percentage, not total GPU utilization. Unavailable counters are not zero.

| Workload | Lively engine mean WS | Smiley engine mean WS | Reduction | Lively total mean WS | Smiley total mean WS | Reduction |
|---|---:|---:|---:|---:|---:|---:|
| Background | 239.28 | 14.05 | 94.1% | 372.47 | 143.36 | 61.5% |
| Library open | 618.82 | 34.83 | 94.4% | 751.99 | 164.38 | 78.1% |

| Engine | Workload | Round | Engine WS | Engine private | Engine CPU % | Renderer WS | Total WS | Total private | Total CPU % | Peak GPU % |
|---|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| Lively 2.2.1.0 | background | 1 | 235.66 | 139.17 | 0.42 | 133.19 | 368.85 | 253.43 | 0.55 | 0 |
| Lively 2.2.1.0 | background | 2 | 242.89 | 141.35 | 4.29 | 133.19 | 376.09 | 255.60 | 4.29 | 0 |
| Lively 2.2.1.0 | library open | 1 | 622.74 | 403.81 | 47.53 | 133.19 | 755.93 | 518.07 | 47.53 | 4 |
| Lively 2.2.1.0 | library open | 2 | 614.90 | 395.80 | 60.55 | 133.14 | 748.04 | 509.92 | 60.55 | 4 |
| Smiley RC2 | background | 1 | 14.02 | 2.00 | 0.14 | 129.14 | 143.16 | 115.47 | 0.56 | 4 |
| Smiley RC2 | background | 2 | 14.08 | 2.01 | 0.28 | 129.48 | 143.55 | 115.59 | 0.28 | 0 |
| Smiley RC2 | library open | 1 | 34.82 | 8.64 | 0.00 | 129.48 | 164.30 | 122.21 | 0.00 | 0 |
| Smiley RC2 | library open | 2 | 34.83 | 8.66 | 0.00 | 129.62 | 164.45 | 122.31 | 0.00 | 0 |

Background engine private bytes averaged 140.26 MiB for Lively and 2.01 MiB for Smiley; library-open engine private bytes averaged 399.81 and 8.65 MiB. Native renderer was mostly idle or covered; GPU samples for it were zero except one Smiley round with a 4% peak. These are reliable short-run management-memory measurements on this hardware, not an active-render comparison or evidence that Smiley is universally faster. Lively's two open UI CPU samples varied and may include UI initialization; no FPS, sustained CPU, power, video/HTML parity or broad hardware claims follow. The sequential order and differing libraries may affect results. The raw process sample CSV is included as `benchmarks/matched-native-20261225.csv`. No independent third-party verification is implied.

