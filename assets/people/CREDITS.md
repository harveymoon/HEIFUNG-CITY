# The people of HEIFUNG://CITY

The bodies, faces, hands and the close suit that clothes are cut from come
from the MakeHuman project's public-domain (CC0 1.0) data:

- MakeHuman (github.com/makehumancommunity/makehuman) commit a8bc2d54ff0ac92e78ff71431b1023eda42bf482, 2024-06-26, data/ (CC0 1.0)
- https://creativecommons.org/publicdomain/zero/1.0/

Only that data was used (the base mesh, its shape targets, the default rig and
its weights), nothing of the MakeHuman program. `tools/people/people.py` makes
the files here from it; `tools/people/sources.lock.json` lists every source
file with its hash. The clothes' cuts, hair, eyes, shoes and the movement are
this game's own, and so are the pictures (`*.dds`: a face's brows, beard, blood,
lines and marks, folds of cloth, strands of hair, pores): `tools/people/pictures.py`
draws them, no photo of anyone went into them. No file here holds an unclothed
body: skin is only kept where clothes leave it open.
