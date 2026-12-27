# fitall.sh : three helpers solve what more.py has not solved; what is finished stays. Locks left by a stopped run are cleared first
cd $(dirname $0); rm -f res/*.lock res/*.tmp*
for i in 1 2 3; do (sleep $((i*3)); NT=1 ./run.sh more.py > tmp/fit$i.log 2>&1) & done; wait
echo solved $(ls res/*.pt | wc -l)
