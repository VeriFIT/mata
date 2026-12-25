# Runs a compiler once one of the compile slots shared by all builds of the user is free.
use strict;
use warnings;
use Fcntl qw(:flock);

# The compiler inherits the lock, which is so released when it exits, however it does.
$^F = 1023;

sub run { exec { $ARGV[0] } @ARGV or die "compile-slot: $ARGV[0]: $!\n" }

my $slots = $ENV{COMPILE_SLOTS} // 0;
run() unless $slots =~ /^[1-9][0-9]*$/;
my $dir = $ENV{COMPILE_SLOTS_DIR} // (($ENV{XDG_RUNTIME_DIR} // '/tmp') . "/compile-slots-$<");
mkdir $dir, 0700;
# In '/tmp', another user may have created the directory, with links to our files in place of the locks.
my @stat = lstat $dir;
run() unless -d _ && $stat[4] == $< && !($stat[2] & 022);

# Only the first in the queue looks for a free slot; the others sleep.
open(my $queue, '>', "$dir/queue") or run();
flock($queue, LOCK_EX) or run();
while (1) {
	for my $i (0 .. $slots - 1) {
		open(my $slot, '>', "$dir/$i") or run();
		if (flock($slot, LOCK_EX | LOCK_NB)) {
			close($queue);
			run();
		}
	}
	select(undef, undef, undef, 0.02);
}
