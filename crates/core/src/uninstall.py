# Removes one installed game (with its update and DLC) from the SD card. The
# title database is backed up and rewritten first; files are only deleted once
# that has been checked.
# Arguments: boot9.bin movable.sed <SD root> <title ID low> <delete save 0|1>
#            <backup folder> <save3ds_fuse or "">
import os
import shutil
import subprocess
import sys
import tempfile
from os.path import isdir, isfile, join

from pyctr.crypto import CryptoEngine
from pyctr.type.sd import SDFilesystem

from custominstall.__main__ import load_cifinish, save_cifinish, save3ds_fuse_path

boot9, movable, root, low, delete_save, backup, save3ds = sys.argv[1:8]
save3ds = save3ds or save3ds_fuse_path
low = low.lower()
if len(low) != 8 or any(c not in '0123456789abcdef' for c in low):
    sys.exit('Not a title ID')
# game, update, DLC
HIGHS = ('00040000', '0004000e', '0004008c')
ids = {high + low for high in HIGHS}

crypto = CryptoEngine(boot9=boot9)
crypto.setup_sd_key_from_file(movable)
sd = SDFilesystem(join(root, 'Nintendo 3DS'), crypto=crypto)
if len(sd.id1s) != 1:
    sys.exit('Expected exactly one ID1 folder, found %d' % len(sd.id1s))
base = join(root, 'Nintendo 3DS', crypto.id0.hex(), sd.current_id1)
database = join(base, 'dbs', 'title.db')
if not isfile(database):
    sys.exit('title.db is missing. Rebuild the database on the console first.')

folders = []
for high in HIGHS:
    parent = join(base, 'title', high)
    if isdir(parent):
        folders += [(high, join(parent, n)) for n in os.listdir(parent) if n.lower() == low]

# back up the databases and the save before touching anything
os.makedirs(backup)
shutil.copy2(database, join(backup, 'title.db'))
if isfile(join(base, 'dbs', 'import.db')):
    shutil.copy2(join(base, 'dbs', 'import.db'), join(backup, 'import.db'))
for high, folder in folders:
    if isdir(join(folder, 'data')):
        shutil.copytree(join(folder, 'data'), join(backup, 'save-' + high))

with tempfile.TemporaryDirectory() as temp:
    work, check = join(temp, 'work'), join(temp, 'check')
    os.mkdir(work)
    os.mkdir(check)

    def database_tool(mode, folder):
        command = [save3ds, '-b', crypto.b9_path, '-m', movable, '--sd', root,
                   '--db', 'sdtitle', folder, mode]
        subprocess.run(command, check=True, stdout=sys.stderr)

    database_tool('-x', work)
    entries = os.listdir(work)
    removed = [n for n in entries if n.lower() in ids]
    if removed:
        for name in removed:
            os.remove(join(work, name))
        try:
            # this empties the database and fills it again
            database_tool('-i', work)
            database_tool('-x', check)
            if sorted(os.listdir(check)) != sorted(os.listdir(work)):
                raise RuntimeError('the rewritten database does not match')
        except BaseException:
            shutil.copy2(join(backup, 'title.db'), database)
            print('The title database was restored from the backup', file=sys.stderr)
            raise

for high, folder in folders:
    if delete_save == '1' or not isdir(join(folder, 'data')):
        shutil.rmtree(folder)
    else:
        for name in os.listdir(folder):
            path = join(folder, name)
            if name.lower() != 'data':
                shutil.rmtree(path) if isdir(path) else os.remove(path)

# don't let the finalizer handle a game that is gone
cifinish_path = join(root, 'cifinish.bin')
if isfile(cifinish_path):
    cifinish = load_cifinish(cifinish_path)
    for title_id in ids:
        cifinish.pop(int(title_id, 16), None)
    save_cifinish(cifinish_path, cifinish)
