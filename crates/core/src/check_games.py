# Compares installed game files with the hashes in their .tmd. Only reads.
# Arguments: boot9.bin movable.sed "<SD>/Nintendo 3DS"
import sys
from hashlib import sha256

from pyctr.crypto import CryptoEngine
from pyctr.type.sd import SDFilesystem
from pyctr.type.tmd import TitleMetadataReader

crypto = CryptoEngine(boot9=sys.argv[1])
crypto.setup_sd_key_from_file(sys.argv[2])
sd = SDFilesystem(sys.argv[3], crypto=crypto)


def check(high, low, id1):
    base = f'title/{high}/{low}/content'
    tmd_name = sorted(n for n in sd.listdir(base, id1=id1) if n.lower().endswith('.tmd'))[-1]
    with sd.open(f'{base}/{tmd_name}', id1=id1) as f:
        tmd = TitleMetadataReader.load(f)
    for record in tmd.chunk_records:
        sub = f'{record.cindex // 256:08x}/' if high == '0004008c' else ''
        path = f'{base}/{sub}{record.id}.app'
        if not sd.isfile(path, id1=id1):
            if high == '0004008c' and record.cindex:
                continue  # DLC that was never downloaded
            raise ValueError(f'{record.id}.app is missing')
        digest = sha256()
        with sd.open(path, id1=id1) as f:
            while chunk := f.read(0x100000):
                digest.update(chunk)
        if digest.digest() != record.hash:
            raise ValueError(f'{record.id}.app is corrupted')


total, bad = 0, []
for id1 in sd.id1s:
    for high in ('00040000', '00040002', '0004000e', '0004008c'):
        if not sd.isdir(f'title/{high}', id1=id1):
            continue
        for low in sd.listdir(f'title/{high}', id1=id1):
            total += 1
            try:
                check(high, low, id1)
            except Exception as e:
                bad.append(f'{(high + low).upper()}: {e}')
print(f'Checked {total} title(s), {len(bad)} with problems')
print('\n'.join(bad))
