# Block diagrams: FIR-Filter.WBSps.ca

Written from `blocks.json` by `tools/block_diagrams.py`; do not edit by hand. Solid lines: audio or data. Dotted lines: side chain or control.

## M404F FIR Filter

Read from: [rust/src/lib.rs](rust/src/lib.rs), [rust/src/wav.rs](rust/src/wav.rs)

```mermaid
flowchart LR
    M404F__input(["RECEIVER"])
    M404F__rack{{"RACK ON"}}
    M404F__pre[/"PRE GAIN AND DRIVE"\]
    M404F__in{{"IN"}}
    M404F__designer[["COEFFICIENT SOURCE"]]
    M404F__coefficient_gain[/"COEFFICIENT GAIN"\]
    M404F__partitions[("RESPONSE PARTITIONS")]
    M404F__frame["INPUT BLOCKS"]
    M404F__forward["FFT 512"]
    M404F__line["SPECTRUM DELAY LINE"]
    M404F__accumulate(("MULTIPLY AND SUM"))
    M404F__inverse["INVERSE FFT"]
    M404F__report>"DELAY SCREEN"]
    M404F__post[/"DRIVE OUT AND TRIM"\]
    M404F__output(["FILTERED FLOW"])
    M404F__input --> M404F__rack
    M404F__rack --> M404F__pre
    M404F__pre --> M404F__in
    M404F__in --> M404F__frame
    M404F__frame --> M404F__forward
    M404F__forward --> M404F__line
    M404F__line --> M404F__accumulate
    M404F__accumulate --> M404F__inverse
    M404F__inverse --> M404F__post
    M404F__post --> M404F__output
    M404F__rack --> M404F__output
    M404F__in --> M404F__post
    M404F__designer -.-> M404F__coefficient_gain
    M404F__coefficient_gain -.-> M404F__partitions
    M404F__coefficient_gain -.-> M404F__report
    M404F__partitions -.-> M404F__accumulate
```

| Block | Role | What it does | Parameters |
|---|---|---|---|
| RECEIVER | input | The source flow, 1 to 64 channels, read by the Tap racks worker (apps/racks) | – |
| RACK ON | switch | Audio pass-through (host: Audio Tap racks) | `racks/m404f/on` |
| PRE GAIN AND DRIVE | gain | Host preamp: gain -20 to +40 dB, then soft clip tanh(k x)/tanh(k), k = drive/10 (Plugin-Core inserts/src/lib.rs) | `racks/m404f/pre_gain_db` `racks/m404f/pre_drive` |
| IN | switch | IN out: straight through with no latency | `racks/m404f/insert` |
| COEFFICIENT SOURCE | control | Windowed sinc low or high pass (Kaiser beta 0 to 14, 15 to 16383 taps, 10 Hz to 22 kHz), or imported text or WAV up to 16384 taps | `racks/m404f/hz` `racks/m404f/taps` `racks/m404f/beta` |
| COEFFICIENT GAIN | gain | -24 to +24 dB on the coefficients | `racks/m404f/gain_db` |
| RESPONSE PARTITIONS | store | Coefficients cut in parts of 256, each padded and transformed (512 point FFT, f64) | – |
| INPUT BLOCKS | delay | The last two blocks of 256 input samples per channel | – |
| FFT 512 | processor | Forward transform once per 256 samples | – |
| SPECTRUM DELAY LINE | delay | Ring of input spectra, one per partition | – |
| MULTIPLY AND SUM | mixer | Sum over partitions of response spectrum x past input spectrum | – |
| INVERSE FFT | processor | Overlap-save: the last 256 samples are kept; latency 256 samples | – |
| DELAY SCREEN | meter | Taps running, convolution latency (256 samples) and the filter's own delay | `racks/m404f/running` `racks/m404f/latency_ms` `racks/m404f/delay_ms` |
| DRIVE OUT AND TRIM | gain | Host output stage: soft clip (drive 0 to 100 percent), then -20 to +20 dB (Plugin-Core inserts/src/lib.rs) | `racks/m404f/out_drive` `racks/m404f/out_db` |
| FILTERED FLOW | output | The output flow of the module | – |
