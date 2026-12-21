"""Classify single-package removals in a read-only, in-memory APT cache."""
import sys

import apt_pkg


def clean(depcache):
    return not (depcache.broken_count or depcache.del_count or depcache.inst_count)


def removable(cache, depcache, name):
    try:
        package = cache[name]
    except KeyError:
        return False
    if package.current_ver is None or package.essential:
        return False
    # Deliberately do not run the resolver: a package is eligible only when
    # deleting it alone keeps the installed dependency graph consistent.
    depcache.mark_delete(package, False)
    allowed = (depcache.marked_delete(package) and depcache.del_count == 1
               and not depcache.broken_count and not depcache.inst_count)
    depcache.mark_keep(package)
    if not clean(depcache):
        raise RuntimeError("Unable to reset the read-only APT removal check")
    return allowed


def main():
    apt_pkg.init_config()
    for key in ("Dir::Cache::pkgcache", "Dir::Cache::srcpkgcache"):
        apt_pkg.config.set(key, "")
    # Use installed packages only; never load repositories or create cache files.
    for key in ("Dir::Etc::sourcelist", "Dir::Etc::sourceparts"):
        apt_pkg.config.set(key, "/dev/null")
    apt_pkg.init_system()
    cache = apt_pkg.Cache(progress=None)
    depcache = apt_pkg.DepCache(cache)
    if not clean(depcache):
        raise RuntimeError("The installed APT dependency graph is already inconsistent")
    for name in sys.argv[1:]:
        if removable(cache, depcache, name):
            print(name)


if __name__ == "__main__":
    main()
