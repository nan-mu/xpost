# XPOST

XPOST loads and runs XDP programs on microcontrollers.

## Language

**Firmware ELF**:
The linked board application that provides the target memory layout.

**XDP ELF**:
The container for an XDP image and its metadata.
_Avoid_: Compact ELF

**SRAM slot**:
A reserved SRAM region for a loaded XDP image.

**Cold storage cell**:
A fixed-size region of the XDP flash partition for one XDP ELF.

**HAL**:
A native MCU firmware baseline that implements the same task as the measured XPOST mode without initializing the XDP runtime or map runtime. For EXB2, each Firmware ELF contains only its selected workload. The implementation may optimize the full firmware for that task.

