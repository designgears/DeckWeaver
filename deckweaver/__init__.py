"""DeckWeaver - Stream Deck plugin for PipeWeaver audio control"""

try:
    from . import _core
except ImportError as exc:
    raise ImportError(
        f"deckweaver._core is not built. "
        f"Build with `./build.sh release` or `pip install .`. "
        f"Original error: {exc}"
    ) from exc

# Re-export public API
VERSION = _core.VERSION
FOCUSED_DEVICE_ID = _core.FOCUSED_DEVICE_ID
HARDWARE_DEVICE_PREFIX = _core.HARDWARE_DEVICE_PREFIX
CLIP_SECONDS = _core.CLIP_SECONDS
MAX_BOOST_DB = _core.MAX_BOOST_DB
SOUND_EXTENSIONS = _core.SOUND_EXTENSIONS
TRIM_WINDOW_MIN_SIZE = _core.TRIM_WINDOW_MIN_SIZE
TRIM_WINDOW_SIZE = _core.TRIM_WINDOW_SIZE
DeckWeaverCore = _core.DeckWeaverCore
ActionConfig = _core.ActionConfig
ActionType = _core.ActionType
AppStream = _core.AppStream
Device = _core.Device
DeviceColor = _core.DeviceColor
DeviceType = _core.DeviceType
HardwareDevice = _core.HardwareDevice
TrimEditor = _core.TrimEditor
action_dimensions = _core.action_dimensions

__version__ = VERSION
__all__ = [
    "VERSION",
    "FOCUSED_DEVICE_ID",
    "HARDWARE_DEVICE_PREFIX",
    "CLIP_SECONDS",
    "MAX_BOOST_DB",
    "SOUND_EXTENSIONS",
    "TRIM_WINDOW_MIN_SIZE",
    "TRIM_WINDOW_SIZE",
    "DeckWeaverCore",
    "ActionConfig",
    "ActionType",
    "AppStream",
    "Device",
    "DeviceColor",
    "DeviceType",
    "HardwareDevice",
    "TrimEditor",
    "action_dimensions",
]
