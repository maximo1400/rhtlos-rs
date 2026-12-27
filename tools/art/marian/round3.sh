cd $(dirname $0); rm -rf tmp/arms3; A=85_3,85_4,85_5,85_6; B=85_7,85_8,85_9,110_1,110_2,110_3; C=110_4,110_5,111_6,111_7,111_8,114_6,116_0
(RIGHT=r NT=1 ./run.sh arms3.py $A >tmp/a1.log 2>&1; OUTW=.4 NT=1 ./run.sh again.py 36_1,127_2,36_0 >tmp/g1.log 2>&1)&
(RIGHT=r NT=1 ./run.sh arms3.py $B >tmp/a2.log 2>&1; MANY=90000 NT=1 ./run.sh arms3.py 109_0,70_3,105_0 >>tmp/a2.log 2>&1)&
(RIGHT=r NT=1 ./run.sh arms3.py $C >tmp/a3.log 2>&1; MANY=90000 NT=1 ./run.sh arms3.py 52_3,104_5,107_6 >>tmp/a3.log 2>&1)&
wait; cat tmp/a?.log tmp/g1.log
