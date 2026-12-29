"""Operations that carry the invariants, and the tests that verify them."""
import ael
import ael.impl
import ael.ref
import ext

ext.DeviceCommand(ref.component("device"), "storage_status") {
    title = "Send storage status"
    statement = "Asks the Pendant for its storage instance, the range of pages it holds, and its session and run numbers."
    sends = "storage status"
}

ext.DeviceCommand(ref.component("device"), "read_sector") {
    title = "Send read sector"
    statement = "Asks the Pendant for a hex dump of the one flash sector that holds a page."
    sends = "ftl read_sector"
    pre = ["The Pendant was found quiet."]
}

ael.Operation(ref.component("device"), "wait_until_quiet") {
    title = "Wait until quiet"
    statement = "Asks for the storage status every second until nothing has changed for 60 seconds, giving up after about 5 minutes."
    calls = [ref.component("device").operation("storage_status")]
    post = ["The returned proof is the only way to call read_page."]
    errors = { DeviceNotQuiet = "The Pendant kept recording, or its storage was cleared." }
    preserves = [ref.invariant("quiet_before_reading")]
}

ael.Operation(ref.component("device"), "read_page") {
    title = "Read a page"
    statement = "Checks before each of up to three reads that the Pendant is still quiet, and returns the sector only when its dump is intact."
    calls = [ref.component("device").operation("storage_status"), ref.component("device").operation("read_sector"), ref.component("format").operation("parse_dump"), ref.component("format").operation("decode")]
    post = ["The returned sector decodes to the requested page."]
    errors = {
        PageErased = "The sector is erased; it is not read again."
        PageGarbled = "No read arrived intact."
        PageOutOfRange = "Another page has replaced the requested one."
        DeviceSilent = "The Pendant did not finish the reply; the page is not read again."
        DeviceNotQuiet = "A recording began or the Pendant restarted, or it did not become quiet again after storing a page."
    }
    preserves = [ref.invariant("quiet_before_reading"), ref.invariant("only_intact_pages"), ref.invariant("private_debug_log")]
}

ael.Operation(ref.component("format"), "parse_dump") {
    title = "Parse a hex dump"
    statement = "Turns a dump into sector bytes only when each of its 256 lines matches the device format exactly."
    preserves = [ref.invariant("only_intact_pages")]
}

ael.Operation(ref.component("format"), "decode") {
    title = "Decode a sector"
    statement = "Decodes the payload after checking the CRC-32 and the page number at 0x12, and reports why a sector is invalid."
    preserves = [ref.invariant("only_intact_pages")]
}

ael.Operation(ref.component("format"), "to_ogg") {
    title = "Write a recording as Ogg"
    statement = "Wraps the packets of a recording in an Ogg Opus stream without changing them."
    preserves = [ref.invariant("original_audio")]
}

ael.Operation(ref.component("store"), "write_whole") {
    title = "Write a whole file"
    statement = "Writes a temporary file beside the target, syncs it, and moves it over the final name."
    effects = { has = ["io"] }
    preserves = [ref.invariant("whole_files")]
}

ael.Operation(ref.component("pull"), "run") {
    title = "Run the pull command"
    statement = "Copies each missing page of a range that the Pendant holds, stopping at the first failure, and neither waits nor reads when no page is missing."
    interface = ref.interface("command_line")
    calls = [ref.component("device").operation("storage_status"), ref.component("device").operation("wait_until_quiet"), ref.component("device").operation("read_page"), ref.component("store").operation("write_whole")]
    satisfies = [ref.requirement("copy_pages")]
}

ael.Operation(ref.component("export"), "run") {
    title = "Run the export command"
    statement = "Decodes every page of a range and writes its recordings, failing when a page is missing or invalid."
    interface = ref.interface("command_line")
    calls = [ref.component("format").operation("decode"), ref.component("format").operation("to_ogg"), ref.component("store").operation("write_whole")]
    satisfies = [ref.requirement("export_recordings")]
}

impl.Bind(ref.component("device")) {
    code = [impl.label("device-commands", purpose = "Pins the variants and the text of every command that can be sent.")]
}

impl.Bind(ref.component("device").operation("wait_until_quiet")) { code = [impl.symbol("Device::wait_until_quiet")] }
impl.Bind(ref.component("device").operation("read_page")) { code = [impl.symbol("Device::read_page")] }
impl.Bind(ref.component("format").operation("parse_dump")) { code = [impl.symbol("parse_dump")] }
impl.Bind(ref.component("format").operation("decode")) { code = [impl.symbol("decode")] }
impl.Bind(ref.component("format").operation("to_ogg")) { code = [impl.symbol("Recording::to_ogg")] }
impl.Bind(ref.component("store").operation("write_whole")) { code = [impl.symbol("write_whole")] }
impl.Bind(ref.component("pull").operation("run")) { code = [impl.symbol("Pull::run")] }
impl.Bind(ref.component("export").operation("run")) { code = [impl.symbol("Export::run")] }

impl.Bind(ref.invariant("read_only_device")) {
    verified_by = [
        impl.symbol("tests::when_some_pages_were_copied_before_pulling_a_range_reads_only_the_others", "src/pull.rs", purpose = "Asserts the exact commands of a pull.")
        impl.symbol("tests::when_the_range_exceeds_what_the_device_holds_pulling_it_reads_no_page", "src/pull.rs", purpose = "Asserts the exact commands of a refused pull.")
        impl.symbol("tests::when_the_first_copy_of_a_page_is_garbled_reading_it_returns_the_intact_second_copy", "src/device.rs", purpose = "Asserts that a retry sends the same read command.")
    ]
    unverified = [impl.Gap { reason = "Connecting to a real port is not tested, so bytes written there would pass the suite." }]
}

impl.Bind(ref.invariant("quiet_before_reading")) {
    verified_by = [
        impl.symbol("tests::when_the_storage_changes_while_waiting_pulling_starts_the_60_seconds_again", "src/pull.rs", purpose = "Changes each of the three numbers during the wait.")
        impl.symbol("tests::when_the_storage_is_cleared_while_waiting_pulling_reads_no_page", "src/pull.rs", purpose = "Sends no read once the storage is another one.")
        impl.symbol("tests::when_the_pendant_never_becomes_quiet_pulling_gives_up_without_reading_a_page", "src/pull.rs", purpose = "Sends no read while recording goes on.")
        impl.symbol("tests::when_a_recording_begins_or_the_pendant_restarts_between_pages_the_pull_stops_and_resumes", "src/pull.rs", purpose = "Sends no further read after a changed session or run.")
        impl.symbol("tests::when_only_the_newest_page_changes_between_pages_pulling_waits_60_seconds_again", "src/pull.rs", purpose = "Waits again after a changed newest page.")
        impl.symbol("tests::when_a_recording_begins_while_waiting_again_the_pull_stops_at_once", "src/pull.rs", purpose = "Sends no read when the session changes during the second wait.")
        impl.symbol("tests::when_the_pendant_restarts_during_a_page_read_the_page_is_not_read_again", "src/pull.rs", purpose = "Sends no second read after a restart cut the first one.")
        impl.symbol("tests::when_the_connection_is_lost_during_a_page_read_the_pull_stops_with_the_earlier_pages_kept", "src/pull.rs", purpose = "Sends nothing after the connection is lost.")
        impl.symbol("tests::when_a_page_read_never_ends_reading_the_page_fails_without_a_second_read", "src/device.rs", purpose = "Sends no second read after an unfinished one.")
        impl.symbol("tests::when_the_first_copy_of_a_page_is_garbled_reading_it_returns_the_intact_second_copy", "src/device.rs", purpose = "Asks for the status before each attempt.")
    ]
    unverified = [impl.Gap { reason = "The status cannot show a recording that begins during a page read, one that pauses for more than 60 seconds, or one on a full Pendant." }]
}

impl.Bind(ref.invariant("only_intact_pages")) {
    verified_by = [
        impl.symbol("tests::when_log_output_is_mixed_into_a_dump_parsing_it_fails", "src/page.rs", purpose = "Rejects log lines between and inside dump lines, and a lost line.")
        impl.symbol("tests::when_two_dump_lines_are_swapped_parsing_it_fails", "src/page.rs", purpose = "Rejects well-formed lines at the wrong offset.")
        impl.symbol("tests::when_a_byte_changed_but_the_dump_is_well_formed_decoding_it_fails", "src/page.rs", purpose = "Rejects a wrong CRC-32.")
        impl.symbol("tests::when_the_counter_differs_from_the_page_number_decoding_matches_only_the_page_number", "src/page.rs", purpose = "Accepts the requested page number under another counter, and rejects another page number under a matching counter.")
        impl.symbol("tests::when_the_sector_is_erased_decoding_it_reports_that", "src/page.rs", purpose = "Rejects an erased sector.")
        impl.symbol("tests::when_every_copy_of_a_page_is_garbled_reading_it_fails", "src/device.rs", purpose = "Returns no page when every read is garbled.")
    ]
}

impl.Bind(ref.invariant("original_audio")) {
    verified_by = [impl.symbol("tests::when_a_recording_is_written_as_ogg_the_opus_packets_are_unchanged", "src/recording.rs", purpose = "Reads the packets back from the Ogg stream and compares them.")]
}

impl.Bind(ref.invariant("whole_files")) {
    verified_by = [
        impl.symbol("tests::when_a_page_is_already_stored_saving_it_again_replaces_the_file_instead_of_rewriting_it", "src/store.rs", purpose = "Fails when a file is written in place.")
        impl.symbol("tests::when_a_page_never_arrives_intact_the_pull_stops_and_leaves_only_whole_pages", "src/pull.rs", purpose = "Lists the stored files after a pull that stopped midway.")
    ]
    unverified = [impl.Gap { reason = "No test kills the process during a write." }]
}

impl.Bind(ref.invariant("private_debug_log")) {
    verified_by = [
        impl.symbol("tests::when_output_holds_audio_and_identifiers_describing_it_names_only_log_sources", "src/device.rs", purpose = "Describes output holding audio bytes and identifiers.")
        impl.symbol("tests::when_a_page_holds_log_text_describing_its_dump_counts_only_lines_the_device_logged", "src/device.rs", purpose = "Keeps log text stored in a page out of the log sources.")
    ]
}

impl.Bind(ref.requirement("copy_pages")) {
    verified_by = [impl.symbol("tests::when_some_pages_were_copied_before_pulling_a_range_reads_only_the_others", "src/pull.rs", purpose = "Resumes a partly copied range.")]
}

impl.Bind(ref.requirement("export_recordings")) {
    verified_by = [impl.symbol("tests::when_pages_were_copied_exporting_them_twice_writes_the_same_files", "src/export.rs", purpose = "Exports the same pages twice without a device.")]
}
