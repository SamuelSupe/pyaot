"""Require the formerly optional import group, then exercise real process queues."""
import logging.config
import multiprocessing as mp
import os
from multiprocessing.managers import ValueProxy, DictProxy, ListProxy
from multiprocessing.pool import ApplyResult
from multiprocessing.queues import SimpleQueue, Queue, JoinableQueue
from weakref import ref


def check_aliases():
    for typ in (ValueProxy, DictProxy, ListProxy, ApplyResult,
                SimpleQueue, Queue, JoinableQueue):
        alias = typ[int]
        assert alias.__origin__ is typ and alias.__args__ == (int,)
        assert alias.__parameters__ == ()
        assert ref(alias)() is alias
        print(typ.__name__, "alias and weakref passed")


def log_to_queue(q):
    logging.config.dictConfig({
        "version": 1,
        # A forked child inherits the logger created during the local check.
        "disable_existing_loggers": False,
        "handlers": {"sink": {
            "class": "logging.handlers.QueueHandler", "queue": q,
        }},
        "root": {"handlers": ["sink"], "level": "DEBUG"},
    })
    try:
        logger = logging.getLogger("probe")
        assert logger.isEnabledFor(logging.INFO)
        logger.info("message %d", 42)
    finally:
        logging.shutdown()


def check_logging(method, with_child):
    ctx = mp.get_context(method)
    q = ctx.Queue()
    child = None
    try:
        if with_child:
            child = ctx.Process(name="log-writer", target=log_to_queue, args=(q,))
            child.start()
            assert child.pid and child.pid != os.getpid()
        else:
            log_to_queue(q)
        event = q.get(timeout=30)
        assert event.name == "probe" and event.levelno == logging.INFO
        assert event.getMessage() == "message 42"
        if with_child:
            assert event.process == child.pid and event.processName == "log-writer"
            child.join(30)
            assert child.exitcode == 0
        else:
            assert event.process == os.getpid()
        print(method, "child" if with_child else "local",
              event.name, event.levelname, event.getMessage())
    finally:
        if child is not None and child.pid is not None:
            if child.is_alive():
                child.terminate()
                child.join(10)
            child.close()
        q.close()
        q.join_thread()


if __name__ == "__main__":
    check_aliases()
    check_logging("spawn", False)
    for method in ("spawn", "fork", "forkserver"):
        check_logging(method, True)
