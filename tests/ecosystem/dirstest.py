import os
os.environ.update({'XDG_DATA_HOME':'/sample/share','XDG_STATE_HOME':'/sample/state','XDG_CACHE_HOME':'/sample/cache','XDG_CONFIG_HOME':'/sample/config'})
import platformdirs
p=platformdirs.PlatformDirs('atlas',version='2')
print(p.user_data_dir,p.user_state_dir,p.user_cache_dir,p.user_config_dir,p.user_cache_path.name)
