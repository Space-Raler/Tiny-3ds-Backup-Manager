# Prints "TITLEID<tab>name<tab>SMDH in hex" for the titles installed on a 3DS SD card.
# Arguments: boot9.bin, movable.sed, the "Nintendo 3DS" folder, [seeddb.bin]
# Only reads from the card.
import sys

from pyctr.crypto import CryptoEngine, load_seeddb
from pyctr.type.sd import SDFilesystem
from pyctr.type.sdtitle import SDTitleReader

boot9, movable, root = sys.argv[1:4]
if len(sys.argv) > 4:
    load_seeddb(sys.argv[4])

crypto = CryptoEngine(boot9=boot9)
crypto.setup_sd_key_from_file(movable)
sd = SDFilesystem(root, crypto=crypto)

for id1 in sd.id1s:
    if not sd.isdir('title/00040000', id1=id1):
        continue
    for low in sd.listdir('title/00040000', id1=id1):
        content = f'title/00040000/{low}/content'
        try:
            tmd = sorted(n for n in sd.listdir(content, id1=id1) if n.lower().endswith('.tmd'))[-1]
            with SDTitleReader(f'{content}/{tmd}', sdfs=sd, sd_id1=id1) as title:
                exefs = title.contents[0].exefs
                name = exefs.icon.get_app_title().short_desc
                try:
                    with exefs.open('icon') as f:
                        smdh = f.read().hex()
                except Exception:
                    smdh = ''
            name = ' '.join(name.split())
            if name:
                print(f'00040000{low.upper()}\t{name}\t{smdh}', flush=True)
        except Exception as e:
            print(f'{low}: {type(e).__name__}: {e}', file=sys.stderr)
