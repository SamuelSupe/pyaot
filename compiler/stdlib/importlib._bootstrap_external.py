"""File import helpers for modules linked into the executable."""
import os
from .machinery import (SOURCE_SUFFIXES, BYTECODE_SUFFIXES, EXTENSION_SUFFIXES,
                        FileFinder, NamespaceLoader, PathFinder, SourceFileLoader)
from .util import MAGIC_NUMBER, decode_source, spec_from_file_location

_path_join = os.path.join
_path_split = os.path.split
_path_isfile = os.path.isfile
_path_isdir = os.path.isdir
_path_isabs = os.path.isabs
_path_stat = os.stat
_path_abspath = os.path.abspath


def _get_supported_file_loaders():
    return [(SourceFileLoader, SOURCE_SUFFIXES)]
