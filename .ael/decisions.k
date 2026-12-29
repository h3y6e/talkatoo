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

ael.Decision("one_sync_command") {
    title = "One sync command"
    statement = "Sync copies pages and converts them in one command that chooses the pages itself, and raw pages are still kept."
    rationale = "Users should not have to know page numbers."
    rejected_alternatives = { separate_pull_and_export = "Both commands take page numbers, which users should not have to give." }
    motivated_by = [ref.requirement("import_recordings")]
    governs = [ref.component("sync")]
}

ael.Decision("address_by_page_number") {
    title = "Address by page number"
    statement = "Pages are counted and stored by page number, and only the device component turns them into sector numbers."
    rationale = "A page number stays unique, while its sector is reused."
    rejected_alternatives = { sector_numbers = "Sectors are reused once the flash wraps." }
    governs = [ref.component("sync"), ref.component("store"), ref.component("device")]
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
    statement = "A Pendant counts as quiet once it has shown no sign of recording for 60 seconds."
    rationale = "Reading while it records makes it reboot, lose audio, and set its clock back, and its status does not say whether it is recording."
    rejected_alternatives = { ten_seconds = "Pauses in measured speech lasted up to 38 seconds, so a shorter wait can end inside a conversation." }
    motivated_by = [ref.invariant("quiet_before_reading")]
    governs = [ref.component("device"), ref.component("sync")]
}

ael.Decision("tell_idle_pages_from_recording") {
    title = "Tell idle pages from recording"
    statement = "A single new page is watched for 10 seconds without reading, and counts as an idle page unless another page follows or the session or run changes."
    rationale = "While recording, the newest page rises every 1 to 2 seconds, and a starting recording changed the session within about a second in all three measurements, whereas idle pages came at least 60 seconds apart."
    rejected_alternatives = { every_new_page_is_a_recording = "An idle Pendant can store a page about every minute, which leaves time for only about 4 pages after each 60-second wait." }
    motivated_by = [ref.invariant("quiet_before_reading"), ref.requirement("import_recordings")]
    governs = [ref.component("device")]
}

ael.Decision("wait_out_recordings") {
    title = "Wait out recordings"
    statement = "While the Pendant is not quiet, sync waits without a time limit and then continues on its own."
    rationale = "The Pendant records speech whenever it hears it, so a sync that fails would have to be started again by hand."
    rejected_alternatives = { fail_and_rerun = "The earlier pull command gave up after 5 minutes and stopped when a recording began." }
    motivated_by = [ref.invariant("quiet_before_reading"), ref.requirement("import_recordings")]
    governs = [ref.component("device"), ref.component("sync")]
}

ael.Decision("no_repeat_of_unfinished_reads") {
    title = "No repeat of unfinished reads"
    statement = "A page read whose reply never ends fails the sync, and only a complete but garbled reply is read again."
    rationale = "The Pendant may be restarting."
    motivated_by = [ref.invariant("quiet_before_reading")]
    governs = [ref.component("device")]
}

ael.Decision("report_damaged_pages") {
    title = "Report damaged pages"
    statement = "A page that is erased, garbled, or replaced is reported and passed over, but only once another page of the same sync arrived intact."
    rationale = "One bad page must not hold back the other recordings, while a sync in which nothing arrives intact says more about the reading than about the pages."
    rejected_alternatives = {
        stop_at_the_page = "Every later recording would stay on the Pendant."
        skip_silently = "It would hide a gap in the recordings."
    }
    motivated_by = [ref.requirement("import_recordings")]
    governs = [ref.component("device"), ref.component("sync")]
}

ael.Decision("position_by_storage_and_page") {
    title = "Position by storage and page"
    statement = "The import position is a page number kept per storage instance, together with the storage run that it was confirmed in."
    rationale = "The Pendant saves its page counter only about every 10 seconds, so after a power loss it can use numbers again, and by the next sync it may have passed the old position."
    rejected_alternatives = { compare_newest_page = "The newest page can already be past the old position, which hides that numbers were used again." }
    motivated_by = [ref.requirement("import_recordings")]
    governs = [ref.component("store"), ref.component("sync")]
}

ael.Decision("new_series_for_reused_numbers") {
    title = "New series for reused numbers"
    statement = "When imported page numbers hold other pages, the import continues in a new series directory after the last page that is the same."
    rationale = "Recordings that were already imported must not be lost."
    rejected_alternatives = { replace_the_pages = "The earlier pages and audio may no longer exist anywhere else." }
    motivated_by = [ref.requirement("import_recordings")]
    governs = [ref.component("store"), ref.component("sync")]
}

ael.Decision("repair_only_unset_clocks") {
    title = "Repair only unset clocks"
    statement = "Only page times near 1970 are repaired, from the time of writing in the sector, and recordings are ordered by page number."
    rationale = "A page that begins right after a restart carries the time since the start, while its sector carries the Unix time."
    rejected_alternatives = { correct_clock_drift = "Times are a guide, so a few minutes do not matter, and setting the clock needs a command that is not permitted." }
    governs = [ref.component("format"), ref.component("sync")]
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
