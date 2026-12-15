"""Makes a saved learner look as if time has passed, to check what only shows on a later
day (an idea that landed becoming solid, quick checks coming due, "ready to lock in").

Run:  python3 scripts/age_learner.py <Learner folder> <seconds>
Every time in `concepts.json`, `checks.json` and `game.json` is moved that many seconds into the past
(172800 is two days). Only for throwaway folders made for a check (`--projects-dir`): the
Learner folder sits next to `Projects`. Stop the app first; it loads these files at start.
"""
import json, sys, pathlib

def shift(v, by):
    if isinstance(v, dict):
        return {k: shift(x, by) for k, x in v.items()}
    if isinstance(v, list):
        return [shift(x, by) for x in v]
    if isinstance(v, int) and not isinstance(v, bool) and 1_500_000_000 < v < 3_000_000_000:
        return v - by
    return v

folder, by = pathlib.Path(sys.argv[1]), int(sys.argv[2])
for name in ('concepts.json', 'checks.json'):
    p = folder / name
    if p.exists():
        p.write_text(json.dumps(shift(json.loads(p.read_text()), by), indent=2))
        print('shifted', p.name)

# The game ledger also keeps day numbers (days since 1970): move them by whole days.
p = folder / 'game.json'
if p.exists():
    g = shift(json.loads(p.read_text()), by)
    d = by // 86400
    g['days'] = [x - d for x in g.get('days', [])]
    g['quests'] = {str(int(k) - d): v for k, v in g.get('quests', {}).items()}
    p.write_text(json.dumps(g, indent=2))
    print('shifted', p.name)
