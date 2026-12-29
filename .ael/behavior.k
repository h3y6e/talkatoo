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
    statement = "Asks for the storage status every second until 60 seconds have passed without a sign of recording and any new page has proved to be an idle one, however long that takes."
    calls = [ref.component("device").operation("storage_status")]
    post = ["The returned proof is the only way to call read_page."]
    preserves = [ref.invariant("quiet_before_reading")]
}

ael.Operation(ref.component("device"), "read_page") {
    title = "Read a page"
    statement = "Checks before each of up to three reads that the Pendant shows no sign of recording, which takes 10 seconds after a single new page, and returns the sector when its dump is intact, what is wrong with the page when it is not, or that the Pendant is no longer quiet."
    calls = [ref.component("device").operation("storage_status"), ref.component("device").operation("read_sector"), ref.component("format").operation("parse_dump"), ref.component("format").operation("decode")]
    post = ["A returned sector decodes to the requested page.", "Once the Pendant is no longer quiet, no page is read until it was found quiet again."]
    errors = { DeviceSilent = "The Pendant did not finish the reply; the page is not read again." }
    preserves = [ref.invariant("quiet_before_reading"), ref.invariant("only_intact_pages"), ref.invariant("private_debug_log")]
}

ael.Operation(ref.component("format"), "parse_dump") {
    title = "Parse a hex dump"
    statement = "Turns a dump into sector bytes only when each of its 256 lines matches the device format exactly."
    preserves = [ref.invariant("only_intact_pages")]
}

ael.Operation(ref.component("format"), "decode") {
    title = "Decode a sector"
    statement = "Decodes the payload after checking the CRC-32 and the page number at 0x12, and reports why a sector is invalid. A page that began before the clock was set is dated from the time it was written."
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

ael.Operation(ref.component("store"), "load_position") {
    title = "Load the import position"
    statement = "Returns how far a storage was imported, or nothing when the newest imported page is not in the data directory."
}

ael.Operation(ref.component("sync"), "check_tail") {
    title = "Check the imported tail"
    statement = "After a restart, compares the newest imported pages with the Pendant, going back to the last one that is the same, also into earlier series. A page that cannot be read decides nothing unless no page is the same. When the imported pages are unchanged, pages passed over after the last one are read again."
    calls = [ref.component("device").operation("read_page")]
    preserves = [ref.invariant("quiet_before_reading")]
}

ael.Operation(ref.component("sync"), "copy") {
    title = "Copy new pages"
    statement = "Saves each page after the import position, then the position itself, until every page is copied or the Pendant is no longer quiet. Erased or damaged pages are reported and passed over once another page arrived intact, or one proved to be erased or replaced."
    calls = [ref.component("device").operation("read_page"), ref.component("store").operation("write_whole"), ref.component("sync").operation("check_tail")]
    post = ["Pages imported earlier are never replaced by other pages with the same number."]
    errors = { PageGarbled = "Every page this sync read arrived garbled, so none was passed over and the next sync reads them again." }
    preserves = [ref.invariant("quiet_before_reading")]
}

ael.Operation(ref.component("sync"), "convert") {
    title = "Convert new pages"
    statement = "Writes the recordings in the pages copied since the last conversion, replacing the file of the last recording when they continue it, and reports pages whose audio cannot be converted."
    calls = [ref.component("format").operation("decode"), ref.component("format").operation("to_ogg"), ref.component("store").operation("write_whole")]
}

ael.Operation(ref.component("sync"), "run") {
    title = "Run the sync command"
    statement = "Converts what an interrupted sync of any storage left, then waits for a quiet Pendant, copies, and converts, starting over whenever the Pendant stops being quiet, until no page is left. It neither waits nor reads when nothing is new, and a dry run only counts the pages."
    interface = ref.interface("command_line")
    calls = [ref.component("device").operation("storage_status"), ref.component("device").operation("wait_until_quiet"), ref.component("store").operation("load_position"), ref.component("sync").operation("copy"), ref.component("sync").operation("convert")]
    satisfies = [ref.requirement("import_recordings")]
}

ael.Operation(ref.component("status"), "run") {
    title = "Run the status command"
    statement = "Reports the free pages, whether the Pendant is nearly full, and the numbers of pages not yet imported and not importable. It says when the first number may be too low because the Pendant restarted."
    interface = ref.interface("command_line")
    calls = [ref.component("device").operation("storage_status"), ref.component("store").operation("load_position")]
    satisfies = [ref.requirement("show_status")]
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
impl.Bind(ref.component("store").operation("load_position")) { code = [impl.symbol("Store::load_position")] }
impl.Bind(ref.component("sync").operation("check_tail")) { code = [impl.symbol("Import::check_tail")] }
impl.Bind(ref.component("sync").operation("copy")) { code = [impl.symbol("Import::copy")] }
impl.Bind(ref.component("sync").operation("convert")) { code = [impl.symbol("Import::convert")] }
impl.Bind(ref.component("sync").operation("run")) { code = [impl.symbol("Sync::run")] }
impl.Bind(ref.component("status").operation("run")) { code = [impl.symbol("Status::run")] }

impl.Bind(ref.invariant("read_only_device")) {
    verified_by = [
        impl.symbol("tests::when_nothing_was_imported_syncing_copies_every_held_page_and_writes_one_file_per_recording", "src/sync.rs", purpose = "Asserts the exact commands of a first sync.")
        impl.symbol("tests::when_no_page_is_new_syncing_neither_waits_nor_reads", "src/sync.rs", purpose = "Asserts the exact commands of a sync without new pages.")
        impl.symbol("tests::when_the_first_copy_of_a_page_is_garbled_reading_it_returns_the_intact_second_copy", "src/device.rs", purpose = "Asserts that a retry sends the same read command.")
    ]
    unverified = [impl.Gap { reason = "Connecting to a real port is not tested, so bytes written there would pass the suite." }]
}

impl.Bind(ref.invariant("quiet_before_reading")) {
    verified_by = [
        impl.symbol("tests::when_a_session_or_run_changes_while_waiting_syncing_starts_the_60_seconds_again", "src/sync.rs", purpose = "Changes the session and the run during the wait.")
        impl.symbol("tests::when_one_idle_page_is_stored_while_waiting_syncing_reads_once_it_was_checked_for_10_seconds", "src/sync.rs", purpose = "Goes on counting after one page, but sends no read before its 10 seconds have passed.")
        impl.symbol("tests::when_a_recording_goes_on_as_syncing_starts_nothing_is_read_until_60_seconds_after_its_last_page", "src/sync.rs", purpose = "Sends no read during a recording that shows only in the newest page.")
        impl.symbol("tests::when_the_storage_is_cleared_while_waiting_syncing_imports_the_new_storage_after_60_seconds", "src/sync.rs", purpose = "Reads no page of the old storage once it is another one, and waits for the new one.")
        impl.symbol("tests::when_the_pendant_keeps_recording_syncing_reads_nothing_until_it_was_quiet_for_60_seconds", "src/sync.rs", purpose = "Sends no read while recording goes on.")
        impl.symbol("tests::when_something_is_stored_between_pages_syncing_waits_10_seconds_for_one_page_and_60_for_a_recording", "src/sync.rs", purpose = "Sends no further read before the wait that one page, two pages at once, or a changed session requires.")
        impl.symbol("tests::when_a_recording_begins_right_after_an_idle_page_syncing_waits_60_seconds_before_the_next_page", "src/sync.rs", purpose = "Notices each sign in the last of the 10 seconds after an idle page.")
        impl.symbol("tests::when_the_pendant_restarts_during_a_page_read_the_page_is_read_again_only_after_60_seconds", "src/sync.rs", purpose = "Sends no second read right after a restart cut the first one.")
        impl.symbol("tests::when_the_connection_is_lost_during_a_page_read_the_next_sync_continues_from_that_page", "src/sync.rs", purpose = "Sends nothing after the connection is lost.")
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
        impl.symbol("tests::when_every_copy_of_a_page_is_garbled_reading_it_returns_no_page", "src/device.rs", purpose = "Returns no page when every read is garbled.")
    ]
}

impl.Bind(ref.invariant("original_audio")) {
    verified_by = [impl.symbol("tests::when_a_recording_is_written_as_ogg_the_opus_packets_are_unchanged", "src/recording.rs", purpose = "Reads the packets back from the Ogg stream and compares them.")]
}

impl.Bind(ref.invariant("whole_files")) {
    verified_by = [
        impl.symbol("tests::when_a_page_is_already_stored_saving_it_again_replaces_the_file_instead_of_rewriting_it", "src/store.rs", purpose = "Fails when a file is written in place.")
        impl.symbol("tests::when_the_connection_is_lost_during_a_page_read_the_next_sync_continues_from_that_page", "src/sync.rs", purpose = "Lists the stored files after a sync that stopped midway.")
    ]
    unverified = [impl.Gap { reason = "No test kills the process during a write." }]
}

impl.Bind(ref.invariant("private_debug_log")) {
    verified_by = [
        impl.symbol("tests::when_output_holds_audio_and_identifiers_describing_it_names_only_log_sources", "src/device.rs", purpose = "Describes output holding audio bytes and identifiers.")
        impl.symbol("tests::when_a_page_holds_log_text_describing_its_dump_counts_only_lines_the_device_logged", "src/device.rs", purpose = "Keeps log text stored in a page out of the log sources.")
    ]
}

impl.Bind(ref.requirement("import_recordings")) {
    verified_by = [
        impl.symbol("tests::when_nothing_was_imported_syncing_copies_every_held_page_and_writes_one_file_per_recording", "src/sync.rs", purpose = "Imports everything without a page number.")
        impl.symbol("tests::when_some_pages_were_imported_syncing_again_reads_only_the_new_ones", "src/sync.rs", purpose = "Reads no imported page again.")
        impl.symbol("tests::when_the_connection_is_lost_during_a_page_read_the_next_sync_continues_from_that_page", "src/sync.rs", purpose = "Continues an interrupted import without missing or repeated pages.")
        impl.symbol("tests::when_an_interrupted_sync_left_pages_of_another_storage_unconverted_syncing_converts_them", "src/sync.rs", purpose = "Finishes what was copied before the storage was cleared.")
        impl.symbol("tests::when_a_recording_goes_on_after_a_sync_the_next_one_extends_its_file", "src/sync.rs", purpose = "Ends with one file for a recording that spans two syncs.")
        impl.symbol("tests::when_pages_are_erased_or_garbled_syncing_reports_them_and_imports_the_others", "src/sync.rs", purpose = "Passes over bad pages and reports them.")
        impl.symbol("tests::when_no_page_arrives_intact_syncing_fails_and_the_next_one_reads_them_again", "src/sync.rs", purpose = "Passes over nothing when the connection garbles every page.")
        impl.symbol("tests::when_the_pendant_used_page_numbers_again_syncing_imports_them_beside_the_earlier_recordings", "src/sync.rs", purpose = "Keeps the earlier pages and audio after page numbers fell back.")
        impl.symbol("tests::when_the_pendant_restarted_after_the_last_pages_were_passed_over_syncing_reads_those_again", "src/sync.rs", purpose = "Misses nothing written under page numbers that were passed over.")
        impl.symbol("tests::when_page_numbers_fall_back_twice_syncing_imports_what_was_written_after_the_second_time", "src/sync.rs", purpose = "Misses nothing when page numbers fall back below the current series.")
        impl.symbol("tests::when_a_page_began_before_the_clock_was_set_decoding_it_dates_it_from_the_time_of_writing", "src/page.rs", purpose = "Repairs a page time near 1970.")
    ]
}

impl.Bind(ref.requirement("show_status")) {
    verified_by = [
        impl.symbol("tests::when_less_than_a_tenth_of_the_pages_is_free_the_room_left_warns_that_the_pendant_is_nearly_full", "src/device.rs", purpose = "Warns on either side of the threshold.")
        impl.symbol("tests::when_pages_are_pending_planning_a_sync_counts_them_and_writes_nothing", "src/sync.rs", purpose = "Counts the pending pages.")
        impl.symbol("tests::when_the_pendant_restarted_since_the_last_sync_planning_one_says_the_count_may_be_low", "src/sync.rs", purpose = "Marks a count that reused page numbers can make too low.")
    ]
}
