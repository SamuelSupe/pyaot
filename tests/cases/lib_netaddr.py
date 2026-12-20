import ipaddress as ip
v4 = ip.ip_network("192.168.2.63/24", strict=False)
print(str(v4), v4.num_addresses, str(v4.netmask), v4[-1].compressed)
print([str(addr) for addr in v4.subnets(new_prefix=26)])
v6 = ip.ip_address("2001:db8:0:ffff:0:0:0:1")
print(v6.compressed, v6.exploded, v6.packed.hex(), str(ip.ip_address(v6.packed)))
print(str(ip.ip_interface("10.0.0.4/24").network))
try:
    ip.ip_address("10.0.0.256")
except ValueError:
    print("invalid")
