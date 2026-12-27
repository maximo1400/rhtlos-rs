import json
from pathlib import Path
folder=Path(__file__).parent
actions=set(map(int,(folder/'drop.txt').read_text().strip().split(',')))
alias=json.load(open(folder/'aliases.json'))
retain={v for k,v in alias.items() if int(k.split('_')[0]) not in actions}
omit=set(alias.values())-retain
if __name__=='__main__':
 print('omitted',len(omit),'remaining',len(retain),len(retain)*16,len(retain)*96)
 print('canonical keys retained because shared:',[k for k in sorted(retain) if int(k.split('_')[0]) in actions])
