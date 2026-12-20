"""Common completion hook for the native event loop."""
from .log import logger
from .events import AbstractEventLoop, SelectorEventLoop

BaseEventLoop = AbstractEventLoop


def _run_until_complete_cb(future):
    future.get_loop().stop()

