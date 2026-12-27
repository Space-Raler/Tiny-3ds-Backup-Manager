# Re-registers installed titles in the SD card's title database, for titles that
# are missing from the HOME Menu. Never writes to, moves or deletes title folders.
# Arguments: boot9.bin movable.sed <SD root> <title.db backup> <save3ds_fuse or ""> [seeddb.bin]
import shutil
import subprocess
import sys
import tempfile
from os.path import join
from random import randint
from types import SimpleNamespace

from pyctr.crypto import CryptoEngine, load_seeddb, get_seed
from pyctr.type.ncch import NCCHReader, NCCHSection
from pyctr.type.sd import SDFilesystem
from pyctr.type.tmd import TitleMetadataReader

from custominstall.__main__ import (get_install_size, load_cifinish, save_cifinish,
                                    save3ds_fuse_path)

boot9, movable, root, backup, save3ds = sys.argv[1:6]
if len(sys.argv) > 6:
    load_seeddb(sys.argv[6])
save3ds = save3ds or save3ds_fuse_path

crypto = CryptoEngine(boot9=boot9)
crypto.setup_sd_key_from_file(movable)
sd = SDFilesystem(join(root, 'Nintendo 3DS'), crypto=crypto)
if len(sd.id1s) != 1:
    sys.exit('Expected exactly one ID1 folder, found %d' % len(sd.id1s))
if not sd.isfile('dbs/title.db'):
    sys.exit('title.db is missing. Rebuild the database on the console first.')


def build_entry(high, low):
    base = f'title/{high}/{low}/content'
    names = sd.listdir(base)
    tmds = sorted(n for n in names if n.lower().endswith('.tmd'))
    cmds = sorted(n for n in sd.listdir(base + '/cmd') if n.lower().endswith('.cmd'))
    if len(tmds) != 1 or len(cmds) != 1:
        raise ValueError('expected one .tmd and one .cmd')
    with sd.open(f'{base}/{tmds[0]}') as f:
        tmd = TitleMetadataReader.load(f)

    # DLC keeps its contents in numbered subfolders
    present = {}
    for record in tmd.chunk_records:
        sub = f'{record.cindex // 256:08x}/' if high == '0004008c' else ''
        path = f'{base}/{sub}{record.id}.app'
        if sd.isfile(path):
            present[record.cindex] = (record, path)
        elif high != '0004008c':
            raise ValueError(f'missing {record.id}.app')
    if 0 not in present:
        raise ValueError('main content is missing')

    with sd.open(present[0][1]) as f:
        ncch = NCCHReader(f, load_sections=True)
        try:
            with ncch.open_raw_section(NCCHSection.ExtendedHeader) as e:
                e.seek(0x230)
                extdata_id = e.read(8)
        except KeyError:
            extdata_id = b'\0' * 8
        version = ncch.version
        product = ncch.product_code.encode('ascii')
        seed = get_seed(ncch.program_id) if ncch.flags.uses_seed else None

    info = SimpleNamespace(tmd=tmd, content_info=[r for r, _ in present.values()])
    entry = b''.join([
        get_install_size(info).to_bytes(8, 'little'),
        (0x40).to_bytes(4, 'little'),
        int(tmd.title_version).to_bytes(2, 'little'),
        version.to_bytes(2, 'little'),
        int(high != '0004008c' and 1 in present).to_bytes(4, 'little'),  # manual
        int(tmds[0][:-4], 16).to_bytes(4, 'little'),
        int(cmds[0][:-4], 16).to_bytes(4, 'little'),
        int(bool(tmd.save_size)).to_bytes(4, 'little'),
        extdata_id[0:4],
        b'\0' * 4,
        (0x100000000).to_bytes(8, 'little'),
        product.ljust(0x10, b'\0'),
        b'\0' * 0x10,
        randint(0, 0xFFFFFFFF).to_bytes(4, 'little'),
        b'\0' * 0x2c,
    ])
    return entry, seed


entries, skipped = {}, []
for high in ('00040000', '00040002', '0004000e', '0004008c'):
    if not sd.isdir(f'title/{high}'):
        continue
    for low in sd.listdir(f'title/{high}'):
        try:
            entries[high + low.lower()] = build_entry(high, low)
        except Exception as e:
            skipped.append(f'{high}{low}: {type(e).__name__}: {e}')
for line in skipped:
    print('Skipped', line, file=sys.stderr)
if not entries:
    sys.exit('No titles could be read')

cifinish_path = join(root, 'cifinish.bin')
cifinish = load_cifinish(cifinish_path)
shutil.copy2(join(root, 'Nintendo 3DS', crypto.id0.hex(), sd.current_id1, 'dbs', 'title.db'), backup)

with tempfile.TemporaryDirectory() as work:
    command = [save3ds, '-b', crypto.b9_path, '-m', movable, '--sd', root, '--db', 'sdtitle', work]
    subprocess.run(command + ['-x'], check=True, stdout=sys.stderr)
    for title_id, (entry, seed) in entries.items():
        with open(join(work, title_id), 'wb') as f:
            f.write(entry)
        cifinish[int(title_id, 16)] = {'seed': seed}
    subprocess.run(command + ['-i'], check=True, stdout=sys.stderr)
save_cifinish(cifinish_path, cifinish)
print(f'{len(entries)} {len(skipped)}')
