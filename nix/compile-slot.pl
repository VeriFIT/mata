# Runs a compiler once one of the compile slots shared by all builds of the user is free.
use strict;
use warnings;
use Fcntl qw(:flock);

# The compiler inherits the lock, which is so released when it exits, however it does.
$^F = 1023;

sub run { exec { $ARGV[0] } @ARGV or die "compile-slot: $ARGV[0]: $!\n" }
sub fail { die "compile-slot: $_[0] (COMPILE_SLOTS=0 builds without the limit)\n" }

my $slots = $ENV{COMPILE_SLOTS} // 0;
$slots =~ /^(0|[1-9][0-9]*)$/ or fail("invalid COMPILE_SLOTS '$slots'");
run() if $slots == 0;

# Not in XDG_RUNTIME_DIR, which not every shell of the user has, nor in the home directory, which machines may share.
my $dir = $ENV{COMPILE_SLOTS_DIR} // "/tmp/compile-slots-$<";
mkdir $dir, 0700 or $!{EEXIST} or fail("$dir: $!");
# Another user may have created the directory, with links to our files in place of the locks.
my @stat = lstat $dir;
-d _ && $stat[4] == $< && !($stat[2] & 022) or fail("$dir: not a private directory of the user");

# Only the first in the queue looks for a free slot; the others sleep.
open(my $queue, '>', "$dir/queue") or fail("$dir/queue: $!");
flock($queue, LOCK_EX) or fail("$dir/queue: $!");
while (1) {
	for my $i (0 .. $slots - 1) {
		open(my $slot, '>', "$dir/$i") or fail("$dir/$i: $!");
		if (flock($slot, LOCK_EX | LOCK_NB)) {
			close($queue);
			run();
		}
	}
	select(undef, undef, undef, 0.02);
}
