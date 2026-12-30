/* Omit DWARF unwind tables from Linux release binaries (panic = "abort").
 * Keep only the tiny crtbegin/crtend sentinel when GNU ld links musl CRT.
 */
SECTIONS {
  .eh_frame : {
    KEEP(*crtbegin*.o(.eh_frame))
    KEEP(*crtend*.o(.eh_frame))
  }
  /DISCARD/ : {
    *(.eh_frame)
    *(.eh_frame.*)
    *(.eh_frame_hdr)
    *(.gcc_except_table)
    *(.gcc_except_table.*)
  }
}
INSERT AFTER .rodata;
