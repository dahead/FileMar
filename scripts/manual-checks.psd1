# The checks on Windows that need a person: scripts\manual-checks.ps1 asks them one by one and records the answers.
# {fixtures} is the folder of test files the script prepares, {filemar} the program it started. Needs names what a
# check cannot do without; the script offers to skip it. Add a check here when a Windows feature can only be tried
# by hand; remove it when an automated test (cargo test, the self-test) covers it.
@{
    Topics = @(
        @{ Id = 'window'; Title = 'Window'; Checks = @(
            @{ Id = 'maximize-button'; Title = 'Maximize button'
               Steps = 'Click the maximize button in the title bar, then click it again. Hover it on Windows 11.'
               Expect = 'Maximizes, then restores to the previous size and place. Windows 11 shows the snap layouts.' }
            @{ Id = 'title-double-click'; Title = 'Title bar double-click'
               Steps = 'Double-click an empty spot of the title bar, twice.'
               Expect = 'Maximizes, then restores.' }
            @{ Id = 'snap-keys'; Title = 'Snap keys'
               Steps = 'Press Win+Up, Win+Down, Win+Left and Win+Right; drag the window against a screen edge.'
               Expect = 'Snaps like any Windows app; restoring brings back the size before.' }
            @{ Id = 'frame'; Title = 'Frame and theme'
               Steps = 'Look at the window border and corners; switch Windows between light and dark mode.'
               Expect = 'Thin border, rounded corners on Windows 11, colors follow the system theme.' }
            @{ Id = 'status-bar'; Title = 'Status bar toggle'
               Steps = 'Turn the status bar off and on (View menu or command palette).'
               Expect = 'It hides and shows; the file list does not jump.' }
            @{ Id = 'tray'; Title = 'Tray icon'
               Steps = 'Settings -> General: turn on "When the last window is closed, keep filemar running in the background"; close the last window; use the tray menu to open and to exit.'
               Expect = 'The icon stays, its menu opens a window again, Exit ends filemar.' }
            @{ Id = 'second-instance'; Title = 'Second start'
               Steps = 'While filemar runs, run & "{filemar}" C:\Windows in PowerShell.'
               Expect = 'C:\Windows opens in the running filemar; Task Manager shows no second filemar process.' }
        ) }
        @{ Id = 'keyboard'; Title = 'Keyboard'; Checks = @(
            @{ Id = 'altgr'; Title = 'AltGr characters'; Needs = 'a German (or other AltGr) keyboard layout'
               Steps = 'Type @ { } [ ] \ ~ | and the euro sign with AltGr in the address bar, the search box and while renaming.'
               Expect = 'Every character appears; no shortcut fires.' }
            @{ Id = 'ctrl-y'; Title = 'Undo and redo in a text field'
               Steps = 'Rename a file: type, press Ctrl+Z, then Ctrl+Y.'
               Expect = 'Undo and redo work inside the field; no file operation is undone or redone.' }
            @{ Id = 'ime'; Title = 'Input method'; Needs = 'a Japanese, Chinese or Korean input method'
               Steps = 'Type with the input method in the search box and in the rename field.'
               Expect = 'The candidate window sits at the caret; the chosen text is inserted.' }
            @{ Id = 'dialog-focus'; Title = 'Focus in dialogs'
               Steps = 'Open Settings and a Properties dialog; move with Tab and Shift+Tab, press Space and Enter.'
               Expect = 'A focus ring shows after the first key; Tab stays inside the dialog; Space toggles, Enter is the default button.' }
            @{ Id = 'menus'; Title = 'Menus by keyboard'
               Steps = 'Press F10, move with the arrow keys into a submenu and out, press Esc; press and release Alt.'
               Expect = 'Like Explorer: the menu bar takes the keys, Esc closes one level, Alt alone opens the first menu.' }
        ) }
        @{ Id = 'copy'; Title = 'Copy engine'; Checks = @(
            @{ Id = 'progress'; Title = 'Progress, pause, cancel'
               Steps = 'Copy {fixtures}\copy\big.bin into {fixtures}\copy\target. Pause, resume, then cancel it.'
               Expect = 'The progress moves, pause stops it, cancel leaves no big.bin in target.' }
            @{ Id = 'streams'; Title = 'Named streams'
               Steps = 'Copy {fixtures}\copy\streams.txt into target. In PowerShell: Get-Content {fixtures}\copy\target\streams.txt -Stream meta'
               Expect = 'Prints "the named stream came along".' }
            @{ Id = 'hidden-system'; Title = 'Hidden and system files'
               Steps = 'Show hidden files. Copy {fixtures}\copy\hidden-system.txt into target twice, the second time choose Replace.'
               Expect = 'Both copies work; attrib target\hidden-system.txt shows H and S.' }
            @{ Id = 'read-only'; Title = 'Read-only files'
               Steps = 'Copy {fixtures}\copy\read-only.txt into target twice (Replace), then delete the copy for good (Shift+Del).'
               Expect = 'Replacing and deleting work without a question about permissions.' }
            @{ Id = 'long-paths'; Title = 'Long paths'
               Steps = 'Open {fixtures}\long down to the last folder; copy {fixtures}\long into target, rename deep.txt in the copy, delete the copy.'
               Expect = 'The folders list, and copy, rename and delete give no errors.' }
            @{ Id = 'links'; Title = 'Links and junctions'
               Steps = 'Copy {fixtures}\links into target.'
               Expect = 'In Developer Mode the junction and the links are copied as links (Properties shows the target); else one message names Developer Mode.' }
            @{ Id = 'cross-volume'; Title = 'Move to another drive'; Needs = 'a second drive (a USB stick will do)'
               Steps = 'Move {fixtures}\copy\dated.txt to the other drive, compare its Properties with the date the script printed.'
               Expect = 'Created and Modified stay 2001-09-09.' }
            @{ Id = 'recycle-bin'; Title = 'Recycle Bin'
               Steps = 'Delete a copied file (Del), open the Recycle Bin in filemar, restore it.'
               Expect = 'It is back at its place with its date.' }
        ) }
        @{ Id = 'drag'; Title = 'Drag and drop, clipboard'; Checks = @(
            @{ Id = 'search-to-explorer'; Title = 'Search results to Explorer'
               Steps = 'Search {fixtures}\search for "report"; select both results (two folders) and drag them into an Explorer window.'
               Expect = 'Both files arrive, each with its own content (report-a.txt: A, report-b.txt: B).' }
            @{ Id = 'more-options'; Title = 'Show more options'
               Steps = 'Right-click the two search results, choose "Show more options", then e.g. Send to -> Desktop.'
               Expect = 'The Windows menu opens and acts on both items.' }
            @{ Id = 'explorer-to-filemar'; Title = 'Explorer to filemar'
               Steps = 'Drag files from Explorer into the file list, onto a folder and onto a tab; once without keys, once with Shift (move), once with Ctrl (copy).'
               Expect = 'Without keys the files are copied (also on the same drive); otherwise copy or move as the keys say; the drop target highlights.' }
            @{ Id = 'clipboard'; Title = 'Clipboard with Explorer'
               Steps = 'Ctrl+C in filemar, Ctrl+V in Explorer; Ctrl+X in Explorer, Ctrl+V in filemar.'
               Expect = 'Copy and move work both ways.' }
            @{ Id = 'rdp-paste'; Title = 'Paste from the remote desktop host'; Needs = 'an RDP session'
               Steps = 'On the RDP client machine copy a large file (> 1 GB); paste it into filemar in the session.'
               Expect = 'The file arrives; filemar stays responsive while it comes.' }
            @{ Id = 'outlook'; Title = 'Outlook attachment'; Needs = 'Outlook'
               Steps = 'Drag an attachment (and a whole mail) from Outlook into filemar.'
               Expect = 'The attachment arrives as a file, the mail as a .msg file.' }
        ) }
        @{ Id = 'preview'; Title = 'Preview'; Checks = @(
            @{ Id = 'preview-handlers'; Title = 'Preview pane with Windows handlers'
               Steps = 'Turn on the preview pane and, in Settings -> Files and folders, "Use Windows previews in the preview pane" (off by default); select {fixtures}\preview\sample.pdf and an Office file of your own; switch fast between files; open a menu and quick look over the pane; turn the setting off and on again; close the window while a preview shows.'
               Expect = 'Previews show and hide while a menu or quick look covers the pane; with the setting off the pane shows no Windows preview; nothing hangs, and no preview host process stays behind (Task Manager).' }
            @{ Id = 'thumbnails'; Title = 'Thumbnails'
               Steps = 'Turn on "Show thumbnails" (View menu; off by default); open a folder with pictures and videos in the large icon view.'
               Expect = 'Thumbnails as in Explorer.' }
            @{ Id = 'quick-look'; Title = 'Quick look'
               Steps = 'Press Space on a picture, the PDF and a text file; move with the arrow keys; Esc.'
               Expect = 'Each shows; Esc closes.' }
        ) }
        @{ Id = 'shell'; Title = 'Windows shell'; Checks = @(
            @{ Id = 'send-to-zip'; Title = 'Send to -> Compressed folder'
               Steps = 'On {fixtures}\long choose "Show more options" -> Send to -> Compressed (zipped) folder.'
               Expect = 'The ZIP appears; filemar stays responsive meanwhile.' }
            @{ Id = 'open-with'; Title = 'Open with'
               Steps = 'Use "Open with" on {fixtures}\preview\sample.pdf; choose another app.'
               Expect = 'The Windows "Open with" dialog opens and the chosen app starts.' }
            @{ Id = 'run-as-admin'; Title = 'Run as administrator'
               Steps = 'Run C:\Windows\System32\notepad.exe as administrator from filemar''s menu.'
               Expect = 'The UAC prompt appears; Notepad runs elevated.' }
            @{ Id = 'default-folders'; Title = 'Open folders with filemar'
               Steps = 'Turn on Settings -> "Open folders with filemar"; double-click a folder on the desktop and the This PC icon; turn it off again.'
               Expect = 'While on, folders open in filemar; afterwards in Explorer again.' }
            @{ Id = 'autostart'; Title = 'Start with Windows'
               Steps = 'Turn on "Start with Windows"; look at Task Manager -> Startup apps; turn it off.'
               Expect = 'filemar is listed while on and gone after.' }
        ) }
        @{ Id = 'drives'; Title = 'Drives and network'; Checks = @(
            @{ Id = 'subst'; Title = 'Drive letters coming and going'
               Steps = 'In a terminal: subst X: "{fixtures}" - wait - subst X: /d. Then the same with net use Y: \\localhost\C$ (needs an administrator) if you can.'
               Expect = 'X: (and Y:) appear in the navigation pane and This PC within a few seconds and go again.' }
            @{ Id = 'usb'; Title = 'USB stick'; Needs = 'a USB stick (passed through to the VM)'
               Steps = 'Plug it in, open it, eject it from filemar.'
               Expect = 'It appears with its label, eject says it is safe to remove, it disappears.' }
            @{ Id = 'iso'; Title = 'Disc'
               Steps = 'Right-click {fixtures}\bluray.iso in filemar -> Mount (or "Show more options" -> Mount); then eject the drive in filemar.'
               Expect = 'A DVD drive "FILEMAR_BD" appears with a disc icon (with the Blu-ray plugin) and goes after the eject.' }
            @{ Id = 'this-pc'; Title = 'This PC'
               Steps = 'Open This PC.'
               Expect = 'Drives with their labels and free space (known gap: items may show only C:\).' }
            @{ Id = 'shares'; Title = 'Share list'; Needs = 'a computer with shares in the network'
               Steps = 'Type \\<server> in the address bar.'
               Expect = 'Its shares are listed (known gap: may not work yet).' }
            @{ Id = 'offline'; Title = 'Network change'
               Steps = 'Disconnect the network (VM: unplug the virtual cable), then connect again.'
               Expect = 'filemar notices both (network drives / status), no hang.' }
        ) }
        @{ Id = 'terminal'; Title = 'Embedded terminal'; Checks = @(
            @{ Id = 'shells'; Title = 'Shells'
               Steps = 'Open the embedded terminal with PowerShell, cmd and (if installed) Git Bash; type, use colors (e.g. Get-ChildItem), resize the pane.'
               Expect = 'Prompt, input, colors and line wrapping are right.' }
            @{ Id = 'cd-follows'; Title = 'Terminal follows the list'
               Steps = 'Turn on "Shell follows folder" (Settings -> Shell; off by default); navigate in the file list, also into {fixtures}\names\R&D 50%.'
               Expect = 'The terminal changes into each folder; the & and % do no harm.' }
            @{ Id = 'running-program'; Title = 'No cd into a running program'
               Steps = 'Run ping -t localhost in the terminal, then navigate in the list; stop ping with Ctrl+C and navigate again.'
               Expect = 'While ping runs nothing is typed into it; afterwards the terminal follows again.' }
        ) }
        @{ Id = 'plugins'; Title = 'Plugins'; Checks = @(
            @{ Id = 'git-case'; Title = 'Git marks, path in another case'; Needs = 'Git and the Git plugin'
               Steps = 'Open {fixtures}\git\repo; then type the same path in other letter case into the address bar (e.g. upper case).'
               Expect = 'The same marks both times: changed.txt modified, the untracked folder and the items in it untracked.' }
            @{ Id = 'bluray-vlc'; Title = 'Blu-ray with VLC'; Needs = 'VLC and the Blu-ray plugin'
               Steps = 'Mount {fixtures}\bluray.iso; right-click the drive -> Play with VLC.'
               Expect = 'VLC starts with the disc (the empty test disc will not play - VLC opening it is enough).' }
            @{ Id = 'tags-dupes'; Title = 'Tags and duplicates'; Needs = 'the File tags and Duplicate finder plugins'
               Steps = 'Tag two files in {fixtures}; search duplicates in {fixtures}\dupes.'
               Expect = 'Tags show in the column and the navigation pane; the duplicate finder lists copy 1.txt and copy 2.txt, not other.txt.' }
            @{ Id = 'disk-usage'; Title = 'Disk usage'; Needs = 'the Disk usage plugin'
               Steps = 'Open {fixtures}; View -> Disk usage; double-click the cell of links; then Up.'
               Expect = 'A treemap of {fixtures} with its size in the header; links shows a.txt only (the junction and the folder link are not entered); Up shows {fixtures} again at once, without scanning.' }
        ) }
    )
}
