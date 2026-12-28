# MIDI 2.0 profile: FIR-Filter.WBSps.ca

Draft, under the development manufacturer identifier 7D. Written by `tools/midi2_profiles.py`; do not edit by hand.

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

Profile `7D 00 00 13 01`. Resources: ResourceList, DeviceInfo, State, X-Blocks.

Blocks and connections: [BLOCKS.md](../BLOCKS.md).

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

A further copy of a rack module is `racks/<module>-<number>/...`, with the same parameters.
