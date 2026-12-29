"""What talkatoo delivers, the boundaries it keeps, and its components."""
import ael
import ael.impl
import ael.ref
import ext

ael.Requirement("copy_pages") {
    title = "Copy pages over USB"
    statement = "A user copies a range of raw flash pages from a Pendant to this computer and can resume an interrupted copy."
}

ael.Requirement("export_recordings") {
    title = "Export playable recordings"
    statement = "A user turns copied pages into one playable Ogg file per recording, repeatedly and without the Pendant."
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

ael.Constraint("export_without_device") {
    title = "Export without the device"
    statement = "Export does not depend on the device component, so copied pages stay convertible when the Pendant is absent."
    category = "policy"
    scope = [ref.component("export")]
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
    statement = "No page is read unless the Pendant was found quiet: its newest page, storage session, and storage run stayed unchanged for 60 seconds, and still were unchanged just before the read."
    scope = [ref.component("device"), ref.component("pull"), ref.interface("device_shell")]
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
    statement = "Exported files hold the Opus packets exactly as the Pendant recorded them, never encoded again."
    scope = [ref.component("format")]
}

ael.Invariant("whole_files") {
    title = "Whole files only"
    category = "safety"
    statement = "A page or audio file appears under its final name only once complete, even when a pull is interrupted."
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
        export = "Offers export as a subcommand."
        pull = "Offers pull as a subcommand."
        shared = "Uses the common options, output, errors, signals, and debug log."
    }
}

ext.Component("pull") {
    title = "Pull command"
    statement = "Copies the requested pages that are not yet stored from the Pendant into the store, reading only while it is quiet."
    satisfies = [ref.requirement("copy_pages")]
    preserves = [ref.invariant("quiet_before_reading")]
    needs = {
        device = "Reads the storage status, waits for a quiet Pendant, and reads pages."
        shared = "Takes the common options and reports progress, results, and failures."
        store = "Skips stored pages and saves new ones."
    }
}

ext.Component("export") {
    title = "Export command"
    statement = "Converts stored pages into one Ogg file per recording without contacting the Pendant."
    satisfies = [ref.requirement("export_recordings")]
    needs = {
        format = "Decodes stored sectors, groups them into recordings, and encodes Ogg."
        shared = "Takes the common options, reports results and failures, and stops when interrupted."
        store = "Loads pages and writes audio files."
    }
    barred = { device = "export_without_device" }
}

ext.Component("device") {
    title = "Pendant connection"
    statement = "Finds the Pendant, sends the read-only commands, reads pages only while it is quiet, and returns only those that arrived intact."
    consumes = [ref.interface("device_shell")]
    satisfies = [ref.requirement("copy_pages")]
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
    satisfies = [ref.requirement("export_recordings")]
    preserves = [ref.invariant("only_intact_pages"), ref.invariant("original_audio")]
    needs = { shared = "Reports audio that cannot be converted." }
    barred = {
        cli = "formats_stand_alone"
        device = "formats_stand_alone"
        export = "formats_stand_alone"
        pull = "formats_stand_alone"
        store = "formats_stand_alone"
    }
}

ext.Component("store") {
    title = "Page and audio store"
    statement = "Keeps raw pages and audio files on disk, separately for each flash storage of a Pendant."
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
    pull = ["pull"]
    export = ["export"]
    device = ["device"]
    format = ["page", "recording"]
    store = ["store"]
    shared = ["args", "output", "error", "signal", "debug_log", "dirs"]
}

_ownership = [impl.Bind(ref.component(name)) { owns = [impl.glob("src/${file}.rs") for file in files] } for name, files in _files]
