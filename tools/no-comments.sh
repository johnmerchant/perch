#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."

git ls-files -co --exclude-standard | perl -e '
use strict;
use warnings;

my $string = qr/"(?:[^"\\]|\\.)*"/s;
my $single = qr/\x27(?:[^\x27\\]|\\.)*\x27/s;
my $slashes = qr{//[^\n]*|/\*.*?\*/}s;
my $hash = qr/(?:(?<=\s)|(?<![\s\S]))#[^\n]*/;
my $heredoc = qr/(?<!<)<<-?\s*(["\x27]?)(\w+)\g{-2}[^\n]*\n.*?\n\s*\g{-1}(?=\n|\z)/s;
my $rust_nested = qr{(/\*(?:[^/*]|/(?!\*)|\*(?!/)|(?-1))*\*/)}s;

my %languages = (
    rust  => [qr/b?r(#*)".*?"\g{-1}/s, qr/[bc]?$string/, qr/b?\x27(?:[^\x27\\\n]|\\[^\n]+?)\x27/, qr{//[^\n]*|$rust_nested}],
    qml   => [$string, $single, qr/`(?:[^`\\]|\\.)*`/s, qr{(?<=[(,=:])\s*/(?![/*])(?:[^/\\\n]|\\.)+/}, $slashes],
    cpp   => [$string, $single, $slashes],
    shell => [$heredoc, qr/\\./s, $string, qr/\x27[^\x27]*\x27/, $hash],
    yaml  => [qr/(?<=[\s\[{,])$string/, qr/(?<=[\s\[{,])\x27[^\x27\n]*\x27/, $hash],
    toml  => [qr/""".*?"""/s, $string, qr/\x27[^\x27\n]*\x27/, qr/#[^\n]*/],
    nix   => [qr/\x27\x27.*?\x27\x27(?![\x27\$\\])/s, $string, qr/#[^\n]*/, qr{/\*.*?\*/}s],
    lines => [qr/^[ \t]*#[^\n]*/m],
    xml   => [qr/<!--.*?-->/s],
);

my @kinds = (
    [qr/\.rs$/, "rust"], [qr/\.(?:qml|js|mjs)$/, "qml"], [qr/\.(?:h|cpp)$/, "cpp"],
    [qr/(?:\.sh|PKGBUILD|\.envrc)$/, "shell"], [qr/\.ya?ml$/, "yaml"],
    [qr/(?:\.toml|Cargo\.lock)$/, "toml"], [qr/\.nix$/, "nix"],
    [qr/(?:\.(?:spec|desktop|notifyrc|budget)|qmldir|\.gitignore)$/, "lines"],
    [qr/\.(?:xml|svg|html)$/, "xml"],
);

my $read_by_a_tool = qr{
    ^\#!/
  | ^//\ SAFETY:
  | ^//\ qmllint\ (?:disable|enable)\b
  | ^\#\ shellcheck\ \w+=
  | ^\#\ v\d+(?:\.\d+)*$
  | ^\#\ zizmor:\ ignore
  | ^\#\ Maintainer:
}x;

my $found = 0;
while (my $file = <STDIN>) {
    chomp $file;
    next if $file =~ m{(?:^|/)Cargo\.lock$} || !-f $file;
    my ($kind) = map { $_->[1] } grep { $file =~ $_->[0] } @kinds or next;
    open my $in, "<", $file or die "$file: $!";
    my $text = do { local $/; <$in> };
    my @tokens = @{ $languages{$kind} };
    my $comment = $kind eq "nix" ? qr/^(?:#|\/\*)/ : $kind =~ /^(?:rust|qml|cpp)$/ ? qr{^(?://|/\*)} : $kind eq "xml" ? qr/^<!--/ : qr/^\s*#/;
    my $any = join "|", map { "(?:$_)" } @tokens;
    my $safety_ends = -1;
    while ($text =~ /($any)/g) {
        my ($token, $start) = ($1, $-[1]);
        next unless $token =~ $comment;
        my $line = 1 + (substr($text, 0, $start) =~ tr/\n//);
        (my $trimmed = $token) =~ s/^\s+//;
        next if $trimmed =~ $read_by_a_tool && ($trimmed !~ /^#!/ || $start == 0);
        (my $first = $trimmed) =~ s/\n.*//s;
        print "$file:$line: $first\n";
        $found++;
    }
}
if ($found) {
    print STDERR "error: $found comments. Say it with a name, a type or a test instead.\n";
    exit 1;
}
print "No comments.\n";
'
