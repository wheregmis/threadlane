#!/usr/bin/env python3
"""Publish a private, verified macOS staging directory without replacing anything."""
import ctypes
import os
import stat
import sys


def identity(st):
    return f"{st.st_dev}:{st.st_ino}"


def owned_directory(path, *, dir_fd=None, private=False, expected=None):
    fd = os.open(path, os.O_RDONLY | os.O_DIRECTORY | os.O_NOFOLLOW, dir_fd=dir_fd)
    try:
        st = os.fstat(fd)
        if st.st_uid != os.getuid() or st.st_mode & (0o077 if private else 0o022):
            raise OSError("staging directory must be owned by this user and not writable by others")
        if expected is not None and identity(st) != expected:
            raise OSError("staging directory identity changed")
        return fd
    except BaseException:
        os.close(fd)
        raise


def publish(parent, parent_id, stage, stage_id, app_id, name):
    if sys.platform != "darwin" or os.path.basename(name) != name or not name.endswith(".app"):
        raise OSError("an unused macOS .app basename is required")
    parent_fd = owned_directory(parent, expected=parent_id)
    try:
        # The private staging directory must be a sibling of the destination.
        if os.path.dirname(stage) != parent:
            raise OSError("staging directory is not in the verified output parent")
        stage_fd = owned_directory(os.path.basename(stage), dir_fd=parent_fd, expected=stage_id, private=True)
        try:
            unpack_fd = owned_directory("unpack", dir_fd=stage_fd)
            try:
                app = os.stat("Threadlane.app", dir_fd=unpack_fd, follow_symlinks=False)
                if not stat.S_ISDIR(app.st_mode) or app.st_uid != os.getuid() or identity(app) != app_id:
                    raise OSError("verified staged app changed")
                # macOS <sys/stdio.h>: RENAME_EXCL, with the already-open parent
                # and private unpack directory. A raced destination file, symlink
                # or directory causes EEXIST, never overwrites or nests in it.
                rename = ctypes.CDLL(None, use_errno=True).renameatx_np
                rename.argtypes = [ctypes.c_int, ctypes.c_char_p, ctypes.c_int, ctypes.c_char_p, ctypes.c_uint]
                rename.restype = ctypes.c_int
                if rename(unpack_fd, b"Threadlane.app", parent_fd, os.fsencode(name), 0x00000004) != 0:
                    error = ctypes.get_errno()
                    raise OSError(error, os.strerror(error))
                published = os.stat(name, dir_fd=parent_fd, follow_symlinks=False)
                if identity(published) != app_id:
                    raise OSError("published app identity changed")
                # If the opened parent was moved during the rename, never claim
                # that its former pathname now contains the staged bundle.
                visible_parent = owned_directory(parent, expected=parent_id)
                os.close(visible_parent)
            finally:
                os.close(unpack_fd)
        finally:
            os.close(stage_fd)
    finally:
        os.close(parent_fd)


def main():
    if len(sys.argv) == 3 and sys.argv[1] == "inspect-parent":
        fd = owned_directory(sys.argv[2])
        try:
            print(identity(os.fstat(fd)))
        finally:
            os.close(fd)
    elif len(sys.argv) == 8 and sys.argv[1] == "publish":
        publish(*sys.argv[2:])
    else:
        raise OSError("invalid exclusive staging action")


if __name__ == "__main__":
    try:
        main()
    except OSError as error:
        print(f"macOS exclusive staging: {error}", file=sys.stderr)
        raise SystemExit(1)
