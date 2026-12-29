"""talkatoo-specific AEL vocabulary: components that may use only what they declare, and the commands the Pendant may receive."""
import ael
import ael.ref

COMPONENTS = ["cli", "device", "format", "serialport", "shared", "status", "store", "sync"]

schema Component[slug: str](ael.Component):
    """A component that may use only the components in `needs`; every other one is forbidden."""
    id = slug
    # Component slug to the reason this component depends on it.
    needs: {str: str} = {}
    # Constraints that explain why particular components are off limits; the rest cite declared_dependencies.
    barred: {str: str} = {}
    uses = [ael.Use(ref.component(name)) { purpose = why } for name, why in needs]
    forbids = [ael.Forbid(ref.component(name)) { per = [ref.constraint(barred[name] or "declared_dependencies")] } for name in COMPONENTS if name != slug and name not in needs]

    check:
        slug in COMPONENTS, "add the component to COMPONENTS in .ael/ext/talkatoo.k so that every other component forbids it"
        all name in needs { name in COMPONENTS } if needs, "needs may name only entries of COMPONENTS"
        all name in barred { name in COMPONENTS and name not in needs } if barred, "a barred component must exist and must not also be needed"

schema DeviceCommand[comp: ael.ComponentRef, slug: str](ael.Operation):
    """A command talkatoo may send to the Pendant. Neither of the two writes to its storage."""
    id = "${comp.id}::${slug}" if (comp and len(slug) > 0) else ""
    component: ael.ComponentRef = comp
    subtype: str = "device_command"
    # Command text before its arguments.
    sends: "storage status" | "ftl read_sector"
    interface = ref.interface("device_shell")
    preserves = [ref.invariant("read_only_device")]

    check:
        comp.id == "device", "only the device component sends commands to the Pendant"
