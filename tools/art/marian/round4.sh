cd $(dirname $0); rm -f alt/*.lock; for i in 1 2 3; do (sleep $i; NT=1 ./run.sh steady.py fit >tmp/st$i.log 2>&1)& done; wait; ls alt/*.pt | wc -l
