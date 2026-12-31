"""Sherwood bowman in russet, bark brown and moss."""
from hart_colors import C, KIND, palette, shade
import bowman_palette

for name,ramp in bowman_palette.C.items():
    C.setdefault(name,ramp)
KIND.update(bowman_palette.KIND)
palette('tab','36152a','a03d1e','ed8530')
palette('mantle hood','231428','653021','bc6225')
palette('hoodlip','331926','91421e','f79b3c')
palette('sleeve','152028','415a28','97ad49')
palette('hose','13182a','3f4925','888f40')
palette('shoe case belt leather','1a1225','633123','c97736')
palette('wood staff','51211b','bd6623','ffcd64')
palette('feather','795039','eac886','fff4c9')
palette('eye brow','150f1d','341d18','653120')
palette('lace string','4b3026','ae834e','f6d899')
palette('stubble','552427','a95734','eda860')
KIND.update(stubble='print',brow='hair')
