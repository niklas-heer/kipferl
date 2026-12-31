import tui

tui.box("3 folders to the USB disk", title="Backup")
tui.table([
    ["Folder", "Files", "Size"],
    ["photos", "1204", "3.1 GB"],
    ["invoices", "42", "18 MB"],
    ["notes", "87", tui.style("2.4 MB", fg="green")],
], headers=True)
tui.progress(3, 3, label="Copying", width=16, color="green")
tui.progress_done()
tui.warning("notes changed while copying")
tui.success("Backup finished")
