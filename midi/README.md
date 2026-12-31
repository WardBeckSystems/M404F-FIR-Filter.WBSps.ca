# MIDI 2.0 profile: FIR-Filter.WBSps.ca

Draft, under the development manufacturer identifier 7D. Written by `midi2_profiles.py` of the site building tools; do not edit by hand.

## Profile messages (universal System Exclusive sub-ID 2)

| Sub-ID | Message |
|---|---|
| `20` | Profile Inquiry |
| `21` | Reply to Profile Inquiry |
| `22` | Set Profile On |
| `23` | Set Profile Off |
| `24` | Profile Enabled Report |
| `25` | Profile Disabled Report |

## racks (bucket CONTROL, 19)

Profile `7D 00 00 13 01`. Resources: ResourceList, DeviceInfo, X-State, X-ParameterList, X-Blocks, X-Blocks.

Blocks and connections: [BLOCKS.md](../BLOCKS.md).

The order is that of every control protocol of the Tap: the inputs, then the named parameters, then bare numbered controls.

### Inputs (source connected, signal state, level)

| Parameter | Kind |
|---|---|
| `inputs/racks/mNf-read-N/source` | text |
| `inputs/racks/mNf-read-N/state` | enum |
| `inputs/racks/mNf-read-N/level_db` | number |

### Parameters

| Parameter | Kind |
|---|---|
| `racks/m404f/beta` | number |
| `racks/m404f/delay_ms` | number |
| `racks/m404f/gain_db` | number |
| `racks/m404f/hz` | number |
| `racks/m404f/insert` | bool |
| `racks/m404f/latency_ms` | number |
| `racks/m404f/on` | bool |
| `racks/m404f/out_db` | number |
| `racks/m404f/out_drive` | number |
| `racks/m404f/pre_drive` | number |
| `racks/m404f/pre_gain_db` | number |
| `racks/m404f/running` | number |
| `racks/m404f/taps` | number |
| `racks/m404f/type` | enum |

An input reads `null` when nothing is connected, `connected` when the Tap does not measure it, `silent` or `active` when it does. A level is given only while the state is `active`.

A further copy of a rack module is `racks/<module>-<number>/...`, with the same parameters.
