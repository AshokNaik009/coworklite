#!/usr/bin/perl
# Change how the built editor pages start. Two things in Trunk's own page make
# the window freeze or an editor hang while it opens:
#
# 1. It waits for the WebAssembly at the top level of a module. When such a page
#    is closed before the wait ends, WebKit's module loader loops for ever. The
#    same steps in a promise are dropped with the page.
# 2. It loads 42 to 122 MB again for every document, and Tauri unpacks the file
#    each time. The page now asks the window around it for the compiled code,
#    which apps/desktop/src/code.ts loads once and shares.
#
# Usage: editor-page.pl index.html...   Needs the pages as Trunk made them.
use strict;
use warnings;

for my $file (@ARGV) {
    open(my $in, '<', $file) or die "$file: $!\n";
    my $page = do { local $/; <$in> };
    close($in);
    my $done = $page =~ s{let wasm;\s*try \{\s*wasm = await init\(\{ module_or_path: '([^']+_bg\.wasm)' \}\);\s*\} catch \(error\) \{\s*(dispatchEvent\(.*?\);)\s*throw error;\s*\}\s*(dispatchEvent\(.*?\);)\s*(?=</script>)}{// Changed by Cowork Lite. See tools/editor-page.pl.
const code = new URL('$1', location.href).href;
init({ module_or_path: window.parent.editorCode?.(code) ?? code }).then(
  (wasm) => {
    $3
  },
  (error) => {
    $2
    throw error;
  },
);
}s;
    # The early download would fetch the same file a second time.
    $page =~ s{<link rel="preload"[^>]*_bg\.wasm"[^>]*>}{}g;
    die "$file: the start script is not the one this expects. Check it before shipping.\n"
        if !$done || $page =~ /\bawait\b|rel="preload"[^>]*wasm/;
    open(my $out, '>', $file) or die "$file: $!\n";
    print $out $page;
    close($out) or die "$file: $!\n";
}
