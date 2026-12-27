# packs, colours and checks; run after run2.sh
cd $(dirname $(realpath $0));set -e;export JOBS=4 DROP=$(cat drop.txt)
for i in {1..25};do nice bash run.sh pack_local "$PWD" >pack.log;grep -q 'packed in' pack.log&&break;done;tail -3 pack.log
for i in {1..15};do nice bash run.sh shared_colours >col.log;grep -q 'all packed' col.log&&break;done;tail -2 col.log
nice bash run.sh validate_pack
