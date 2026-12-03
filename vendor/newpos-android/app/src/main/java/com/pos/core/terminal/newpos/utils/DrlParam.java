package com.pos.core.terminal.newpos.utils;

public class DrlParam {
    public DrlParam(){};
    private byte[]serviceid;
    private byte index;
    private byte[]prmacq_legacy;
    private byte[]kcv;
    private byte[]prmacq_no_legacy;
    private byte[]kcv_no_legacy;
    public void SetServiceid(byte []temp) {
        this.serviceid=temp;
    }
    public byte[]GetServiceid() {
        return this.serviceid;
    }
    public void SetIndex(byte temp) {
        this.index=temp;
    }
    public byte GetIndex() {
        return this.index;
    }
    public void SetPrmacqLegacy(byte[] temp){
        this.prmacq_legacy=temp;
    }
    public byte[] GetPrmacqLegacy() {
        return this.prmacq_legacy;
    }
    public void SetKcv(byte[]temp){
        this.kcv=temp;
    }
    public byte[]GetKcv() {
        return kcv;
    }
    public void SetPrmacqNoLegacy(byte[] temp){
        this.prmacq_no_legacy=temp;
    }
    public byte[] GetPrmacqNoLegacy() {
        return this.prmacq_no_legacy;
    }
    public void SetKcvNoLegacy(byte[]temp){
        this.kcv_no_legacy=temp;
    }
    public byte[]GetKcvNoLegacy() {
        return kcv_no_legacy;
    }
}
