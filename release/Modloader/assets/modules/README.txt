Drop part modules (.seria) here, or in subfolders.
A module is a Body cut-out from Libraries/parts.seria and/or a Stats cut-out from Libraries/OL.seria.
Copy the block including its m_children=15 (Body) or m_stats=2051 (Stats) line; full parts.seria/OL.seria exports also work.
Modules are written into the on-disk Libraries/parts.seria and Libraries/OL.seria files at the next game launch, before the libraries load; existing OIDs always win.
Injected OIDs are tracked in ../.exted_modules_manifest.tsv; deleting a module removes its injected entries on the next launch.
Check the Modloader log for merged/removed/skipped OIDs; backups are Libraries/parts.seria.exted_modules.bak and Libraries/OL.seria.exted_modules.bak.
