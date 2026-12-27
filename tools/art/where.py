"""where.py RHS [MISSION]: where a figure stands in the missions: mission, name, place; and the heroes of those missions. Run in the engine's worktree"""
import sys,json,subprocess
from pathlib import Path
for f in sorted(Path('game/DATA/Levels').glob((sys.argv[2] if len(sys.argv)>2 else '')+'*.rhm')):
    a=json.loads(subprocess.run([sys.executable,'tools/rhlevel.py','actors',str(f)],capture_output=True,text=True).stdout or '[]')
    n=[(q.get('script') or q.get('name'),q.get('x'),q.get('y')) for q in a if (q.get('rhs') or '').lower().startswith(sys.argv[1].lower())]
    if n:print(f.stem,n[:4],'heroes',[(q.get('script') or q.get('name') or q.get('rhs'),q.get('x'),q.get('y')) for q in a if q['kind']=='hero'][:2])
