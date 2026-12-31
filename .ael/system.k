"""What talkatoo delivers, the boundaries it keeps, and its components."""
import ael
import ael.impl
import ael.ref
import ext

ael.Requirement("import_recordings") {
    title = "Import new recordings"
    statement = "A user runs one command, without naming pages, and gets every recording not yet imported from the Pendant as one playable Ogg file; an interrupted import continues without missing or repeated pages."
}

ael.Requirement("show_status") {
    title = "Show what is left"
    statement = "A user sees how much room the Pendant has left, whether it is nearly full, and how much is not yet imported."
}

ael.Interface("command_line") {
    title = "Command line"
    statement = "Scripts and people run talkatoo subcommands and read text or versioned JSON lines from stdout."
    mechanism = "api"
}

ael.Interface("device_shell") {
    title = "Pendant serial shell"
    statement = "The Pendant answers text commands on a USB serial port that also carries its log output."
    mechanism = "wire"
    preserves = [ref.invariant("read_only_device"), ref.invariant("quiet_before_reading")]
}

ael.Interface("flash_page") {
    title = "Flash page format"
    statement = "A 4096-byte sector holds a page number, a payload length, a Protobuf payload, and a trailing CRC-32."
    mechanism = "format"
}

ael.Constraint("formats_stand_alone") {
    title = "Formats stand alone"
    statement = "The format component depends on no device, store, or command component."
    category = "policy"
    scope = [ref.component("format")]
}

ael.Constraint("declared_dependencies") {
    title = "Declared dependencies"
    statement = "A component uses only the components it declares, each with the reason it is needed."
    category = "policy"
    scope = [ref.component(name) for name in ext.COMPONENTS]
}

ael.Invariant("read_only_device") {
    title = "Read-only device access"
    category = "safety"
    statement = "The Pendant is sent only `storage status` and `ftl read_sector`, neither of which writes to its storage."
    scope = [ref.component("device"), ref.interface("device_shell")]
}

ael.Invariant("quiet_before_reading") {
    title = "Quiet before reading"
    category = "safety"
    statement = "No page is read unless the Pendant showed no sign of recording for 60 seconds and shows none just before the read. A changed storage session or run is a sign, and so is a newest page that rises again within 10 seconds, or by more than one at once. After a single new page nothing is read until those 10 seconds have passed."
    scope = [ref.component("device"), ref.component("sync"), ref.interface("device_shell")]
}

ael.Invariant("only_intact_pages") {
    title = "Only intact pages accepted"
    category = "safety"
    statement = "A page whose dump format, CRC-32, or page number does not match the request is never accepted."
    scope = [ref.component("format"), ref.component("device")]
}

ael.Invariant("original_audio") {
    title = "Original audio kept"
    category = "safety"
    statement = "Audio files hold the Opus packets exactly as the Pendant recorded them, never encoded again."
    scope = [ref.component("format")]
}

ael.Invariant("whole_files") {
    title = "Whole files only"
    category = "safety"
    statement = "A page or audio file appears under its final name only once complete, even when a sync is interrupted."
    scope = [ref.component("store")]
}

ael.Invariant("private_debug_log") {
    title = "Private debug log"
    category = "security"
    statement = "Raw Pendant output enters the debug log only as line counts and log source names, never as text."
    scope = [ref.component("device")]
}

ext.Component("cli") {
    title = "Command line"
    statement = "Parses the arguments, runs the chosen command, and turns failures into messages and exit codes."
    implements = [ref.interface("command_line")]
    needs = {
        shared = "Uses the common options, output, errors, signals, and debug log."
        status = "Offers status as a subcommand."
        sync = "Offers sync as a subcommand."
    }
}

ext.Component("sync") {
    title = "Sync command"
    statement = "Copies every page not yet imported from the Pendant into the store, reading only while it is quiet, and turns stored pages into one Ogg file per recording."
    satisfies = [ref.requirement("import_recordings")]
    preserves = [ref.invariant("quiet_before_reading")]
    needs = {
        device = "Reads the storage status, waits for a quiet Pendant, and reads pages."
        format = "Decodes stored sectors, groups them into recordings, and encodes Ogg."
        shared = "Takes the common options, reports progress, results, and failures, and stops when interrupted."
        store = "Keeps the import position, saves and loads pages, and writes audio files."
    }
}

ext.Component("status") {
    title = "Status command"
    statement = "Reports the room left on the Pendant and the pages not yet imported, reading no page and writing no file."
    satisfies = [ref.requirement("show_status")]
    needs = {
        device = "Reads the storage status."
        shared = "Takes the common options and reports results and failures."
        store = "Loads the import position."
    }
}

ext.Component("device") {
    title = "Pendant connection"
    statement = "Finds the Pendant, sends the read-only commands, reads pages only while it is quiet, and returns only those that arrived intact."
    consumes = [ref.interface("device_shell")]
    satisfies = [ref.requirement("import_recordings"), ref.requirement("show_status")]
    preserves = [ref.invariant("read_only_device"), ref.invariant("quiet_before_reading"), ref.invariant("only_intact_pages"), ref.invariant("private_debug_log")]
    needs = {
        format = "Checks that a dump holds the requested page."
        serialport = "Finds the Pendant among the USB serial ports and opens it."
        shared = "Reports failures, records the shape of replies, and stops waiting when interrupted."
    }
}

ext.Component("format") {
    title = "Page and recording formats"
    statement = "Decodes flash pages, rejecting any that are not exactly the requested one, and joins their audio into Ogg Opus recordings."
    implements = [ref.interface("flash_page")]
    satisfies = [ref.requirement("import_recordings")]
    preserves = [ref.invariant("only_intact_pages"), ref.invariant("original_audio")]
    needs = { shared = "Reports audio that cannot be converted." }
    barred = {
        cli = "formats_stand_alone"
        device = "formats_stand_alone"
        status = "formats_stand_alone"
        store = "formats_stand_alone"
        sync = "formats_stand_alone"
    }
}

ext.Component("store") {
    title = "Page, audio, and position store"
    statement = "Keeps raw pages, audio files, and the import position on disk, separately for each flash storage of a Pendant and for each series of page numbers in it."
    preserves = [ref.invariant("whole_files")]
    needs = { shared = "Reports failed file operations." }
}

ext.Component("shared") {
    title = "Shared support"
    statement = "Provides the common options, output, errors, signal handling, debug log, and default directories, and depends on no other component."
}

ext.Component("serialport") {
    title = "serialport"
    statement = "Lists USB serial ports and opens the one that belongs to the Pendant. Only the device component uses it."
    external = True
}

_files: {str: [str]} = {
    cli = ["main", "cli"]
    sync = ["sync"]
    status = ["status"]
    device = ["device"]
    format = ["page", "recording"]
    store = ["store", "position"]
    shared = ["args", "output", "error", "signal", "debug_log", "dirs"]
}

_ownership = [impl.Bind(ref.component(name)) { owns = [impl.glob("src/${file}.rs") for file in files] } for name, files in _files]
