"""What `sys` says about Python itself, which isn't there when a compiled program runs."""
import sys

print(sys.prefix != sys.base_prefix, sys.orig_argv, sys.builtin_module_names)
print(sys.getsizeof([1]), sys.getrefcount("a"), sys.thread_info)
sys.meta_path.append(3)
sys.setprofile(None)
sys.displayhook = print
sys.unraisablehook = print
sys.breakpointhook = print
sys.addaudithook(print)
