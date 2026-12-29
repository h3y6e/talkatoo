"""Decisions in force, each taken from a commit message, a pull request, or a planning note."""
import ael
import ael.ref

ael.Decision("read_over_usb") {
    title = "Read over USB"
    statement = "Talkatoo reads the Pendant through its USB serial shell and has no Bluetooth support."
    rationale = "USB needs no pairing and was verified on a real Pendant."
    rejected_alternatives = { bluetooth = "It needs pairing; it is considered again only if USB turns out not to be enough." }
    governs = [ref.component("device"), ref.interface("device_shell")]
}

ael.Decision("separate_pull_and_export") {
    title = "Separate pull and export"
    statement = "Copying pages and converting them are separate commands that share only the stored raw pages."
    rationale = "Conversion can be repeated from raw pages without the device."
    motivated_by = [ref.requirement("export_recordings"), ref.constraint("export_without_device")]
    governs = [ref.component("pull"), ref.component("export")]
}

ael.Decision("address_by_page_number") {
    title = "Address by page number"
    statement = "Commands take page numbers, and only the device component turns them into sector numbers."
    rationale = "A page number stays unique, while its sector is reused."
    rejected_alternatives = { sector_numbers = "Sectors are reused once the flash wraps." }
    governs = [ref.component("shared"), ref.component("pull"), ref.component("export"), ref.component("device")]
}

ael.Decision("strict_page_acceptance") {
    title = "Strict page acceptance"
    statement = "A page is accepted only when all 256 dump lines match exactly, the CRC-32 matches, and its number is at offset 0x12."
    rationale = "The serial port also carries log lines, and the last 4 bytes of a sector are the CRC-32 of the rest."
    rejected_alternatives = { number_at_0x0a = "It is a counter that also advances for pages lost before they were written, as measured after restarts, so valid pages would be rejected." }
    motivated_by = [ref.invariant("only_intact_pages")]
    governs = [ref.component("format"), ref.component("device")]
}

ael.Decision("sixty_quiet_seconds") {
    title = "Sixty quiet seconds"
    statement = "A Pendant counts as quiet once its newest page, session, and run numbers have not changed for 60 seconds."
    rationale = "Reading while it records makes it reboot, lose audio, and set its clock back, and its status does not say whether it is recording."
    rejected_alternatives = { ten_seconds = "Pauses in measured speech lasted up to 38 seconds, so a shorter wait can end inside a conversation." }
    motivated_by = [ref.invariant("quiet_before_reading")]
    governs = [ref.component("device"), ref.component("pull")]
}

ael.Decision("session_change_ends_pull") {
    title = "Session change ends pull"
    statement = "Once reading has begun, a changed session or run number ends the pull, while a changed newest page alone restarts the wait."
    rationale = "The session number rises when a recording starts, but an idle Pendant also stores a page every few minutes."
    motivated_by = [ref.invariant("quiet_before_reading")]
    governs = [ref.component("device"), ref.component("pull")]
}

ael.Decision("no_repeat_of_unfinished_reads") {
    title = "No repeat of unfinished reads"
    statement = "A page read whose reply never ends fails the pull, and only a complete but garbled reply is read again."
    rationale = "The Pendant may be restarting."
    motivated_by = [ref.invariant("quiet_before_reading")]
    governs = [ref.component("device")]
}

ael.Decision("stop_at_erased_pages") {
    title = "Stop at erased pages"
    statement = "A pull fails when a page inside the requested range is erased instead of skipping it."
    rationale = "No erased page was seen inside the stored range, so one is unexpected."
    rejected_alternatives = { skip_erased_pages = "Skipping one would hide a gap in the copied pages." }
    governs = [ref.component("device"), ref.component("pull")]
}

ael.Decision("pages_per_storage") {
    title = "Pages kept per storage"
    statement = "Pages are kept in a separate directory for each storage instance that the Pendant reports."
    rationale = "Page numbers from another storage cannot be mistaken for pages already copied."
    governs = [ref.component("store")]
}

ael.Decision("join_short_pauses") {
    title = "Join short pauses"
    statement = "Audio is joined into one recording unless the pause between packets exceeds 5 seconds."
    rationale = "The Pendant also stops and restarts when speech pauses for a second or two."
    rejected_alternatives = { device_stop_marker = "The Pendant also stops for pauses of about 1.5 seconds, which cuts one recording in two." }
    governs = [ref.component("format")]
}

ael.Decision("closed_command_type") {
    title = "Closed command type"
    statement = "The two permitted commands are the only variants of the type that the device component can send."
    rationale = "Only `storage status` and `ftl read_sector` may be sent."
    motivated_by = [ref.invariant("read_only_device")]
    governs = [ref.component("device")]
}

ael.Decision("log_only_the_shape") {
    title = "Log only the shape"
    statement = "Of raw Pendant output, the debug log records only how many lines arrived and which log sources they name."
    rationale = "Device output can hold audio and identifiers."
    motivated_by = [ref.invariant("private_debug_log")]
    governs = [ref.component("device"), ref.component("shared")]
}

ael.Decision("second_signal_ends_process") {
    title = "Second signal ends process"
    statement = "The first SIGINT or SIGTERM stops at a safe point, and a repeated one ends the process at once."
    rationale = "A blocked stdout otherwise keeps the program from reacting to Ctrl-C."
    governs = [ref.component("shared")]
}
