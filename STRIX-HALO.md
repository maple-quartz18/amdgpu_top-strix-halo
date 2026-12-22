# Strix Halo telemetry on Z13

This local build is based on upstream amdgpu_top v0.11.5. Run it as
`amdgpu_top-strix-halo`. The original executable can still be used as
`amdgpu_top`.

```sh
amdgpu_top-strix-halo --apu --no-pc
amdgpu_top-strix-halo --apu --no-pc --gui
amdgpu_top-strix-halo --json --gpu-metrics
amdgpu_top-strix-halo --apu --no-pc --json -n 3
```

The TUI GPU Metrics panel and GUI GPU Metrics tab display the Strix Halo
section. JSON retains the original keys and adds `strix_halo`, including the
full 264-byte sysfs record as an array of bytes. Each UI uses the same record
as the legacy GPU Metrics decoder.

The power fields are independent firmware-reported values in mW. CPU C0
is in percent, UMA DRAM bandwidth in MB/s, frequency limits in MHz and the
filter time constant in µs. Throttle residency is shown in raw counter units.
A single sample has no delta. All-ones sentinels are invalid. A clock step
backwards or a counter dropping to zero yields a reset status. A high-to-low
transition near the unsigned boundary is a possible wrap, with the candidate
modular delta. Other backwards changes are ambiguous. No residency percentage
or duration is derived from these counters.

Set `AMDGPU_TOP_RT2=1` to request a gfxco4 rt2 snapshot beside each GPU Metrics
sample on PCI device 0x1586. This is opt-in. It uses the existing permission
boundary and reads the existing device. The device open refreshes the PM
table through the driver. The two samples are sequential, with the capture
completion delay in JSON. Avoid polling during mailbox tuning or with
another SMU utility. The full 4136-byte read is checked before using selected
offsets. PM field `0x558` is the reported frequency. Fields `0x54C`, `0xA34`
and `0xA38` remain raw firmware values. They carry no calibrated voltage or
gate-state claim. Permission, unavailable, invalid and I/O errors are
reported separately.
